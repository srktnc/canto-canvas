//! Local glTF TRS clips and linear blend skinning in normalized scene space.
mod morph;
use crate::{
    gizmo::{Gizmo, Pose},
    model::Node,
};
use canto_host::Result;
use glam::{Mat4, Quat, Vec3, Vec4};
use gltf::animation::{Interpolation, util::ReadOutputs};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
enum Property {
    Translation,
    Rotation,
    Scale,
    Weights(usize, usize),
}
struct Channel {
    node: usize,
    property: Property,
    times: Vec<f32>,
    values: Vec<Vec4>,
    interpolation: Interpolation,
}
impl Channel {
    fn sample(&self, time: f32) -> Vec4 {
        let hi = self.times.partition_point(|&t| t <= time);
        let lo = hi.saturating_sub(1);
        let cubic = self.interpolation == Interpolation::CubicSpline;
        let value = |i| self.values[if cubic { 3 * i + 1 } else { i }];
        let a = value(lo);
        if hi == 0 || hi == self.times.len() || self.interpolation == Interpolation::Step {
            return a;
        }
        let dt = self.times[hi] - self.times[lo];
        let u = (time - self.times[lo]) / dt;
        let b = value(hi);
        if cubic {
            let u2 = u * u;
            let u3 = u2 * u;
            let p = a * (2. * u3 - 3. * u2 + 1.)
                + self.values[3 * lo + 2] * (dt * (u3 - 2. * u2 + u))
                + b * (3. * u2 - 2. * u3)
                + self.values[3 * hi] * (dt * (u3 - u2));
            if self.property == Property::Rotation {
                p.try_normalize().unwrap_or(a)
            } else {
                p
            }
        } else if self.property == Property::Rotation {
            let q = |v: Vec4| Quat::from_array(v.to_array()).normalize();
            Vec4::from_array(q(a).slerp(q(b), u).to_array())
        } else {
            a.lerp(b, u)
        }
    }
}
struct Clip {
    name: String,
    duration: f32,
    channels: Vec<Channel>,
}
impl Clip {
    fn tick(&self, time: f32, dt: f32) -> f32 {
        if self.duration > 0. {
            (time + dt).rem_euclid(self.duration)
        } else {
            0.
        }
    }
    fn sample(
        &self,
        time: f32,
        rest: &[Pose],
        local: &mut [Pose],
        defaults: &[f32],
        weights: &mut [f32],
    ) {
        weights.copy_from_slice(defaults);
        local.copy_from_slice(rest);
        for channel in &self.channels {
            let p = &mut local[channel.node];
            let v = channel.sample(time);
            match channel.property {
                Property::Weights(start, count) => {
                    weights[start..start + count].copy_from_slice(&v.to_array()[..count])
                }
                Property::Translation => p.position = v.truncate(),
                Property::Scale => p.scale = v.truncate(),
                Property::Rotation => p.rotation = Quat::from_array(v.to_array()).normalize(),
            }
        }
    }
}

struct Fade {
    // Interruptions use a snapshot instead of a recursively growing stack of clips.
    outgoing: Option<(usize, f32)>,
    elapsed: f32,
    duration: f32,
}

struct Joint {
    node: usize,
    inverse_bind: Mat4,
}

pub struct Rig {
    pub morph: morph::Morph,
    clips: Vec<Clip>,
    clip: usize,
    time: f32,
    fade: Option<Fade>,
    source: Vec<Pose>,
    rest: Vec<Pose>,
    local: Vec<Pose>,
    fixed: Vec<Option<Mat4>>,
    world: Vec<Mat4>,
    pub axes: Vec<Mat4>,
    joints: Vec<Joint>,
    pub influences: Vec<[u32; 16]>,
    pub palette: Vec<[f32; 16]>,
    center: Vec3,
    radius: f32,
}
impl Rig {
    pub fn load(
        doc: &gltf::Document,
        buffers: &[gltf::buffer::Data],
        nodes: &[Node],
        face_count: usize,
    ) -> Result<Option<Self>> {
        let skinned = nodes.iter().any(|n| n.skinned);
        if !skinned
            && doc.animations().next().is_none()
            && !doc
                .meshes()
                .any(|m| m.primitives().any(|p| p.morph_targets().len() != 0))
        {
            return Ok(None);
        }
        let source: Vec<_> = doc.nodes().collect();
        // One 64-byte record per expanded vertex, within the default
        // 128 MiB storage binding limit requested by the viewer.
        if skinned && face_count > 128 * 1024 * 1024 / (3 * 64) {
            return Err("skin vertex stream exceeds 128 MiB".into());
        }
        let index: HashMap<_, _> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.source, i))
            .collect();
        if index.len() != nodes.len() {
            return Err("duplicate animated node".into());
        }
        let mut fixed = Vec::new();
        let mut rest = Vec::new();
        let mut joints = vec![];
        let mut influences = if skinned {
            vec![[0; 16]; face_count * 3]
        } else {
            vec![]
        };
        let get = |b: gltf::Buffer<'_>| Some(&buffers[b.index()].0[..]);
        for n in nodes {
            let node = &source[n.source];
            let (pose, matrix) = match node.transform() {
                gltf::scene::Transform::Matrix { matrix } => {
                    (Pose::default(), Some(Mat4::from_cols_array_2d(&matrix)))
                }
                gltf::scene::Transform::Decomposed {
                    translation,
                    rotation,
                    scale,
                } => (
                    Pose {
                        position: translation.into(),
                        scale: scale.into(),
                        rotation: Quat::from_array(rotation).normalize(),
                    },
                    None,
                ),
            };
            fixed.push(matrix);
            rest.push(pose);
            let Some(skin) = node.skin() else {
                continue;
            };
            let first = joints.len();
            if first + skin.joints().len() > 128 * 1024 * 1024 / 64 {
                return Err("skin palette exceeds 128 MiB".into());
            }
            let inverse: Vec<_> = skin
                .reader(get)
                .read_inverse_bind_matrices()
                .map(|it| it.map(|m| Mat4::from_cols_array_2d(&m)).collect())
                .unwrap_or_else(|| vec![Mat4::IDENTITY; skin.joints().len()]);
            if inverse.len() != skin.joints().len() || inverse.iter().any(|m| !m.is_finite()) {
                return Err("invalid inverse bind matrices".into());
            }
            for (bone, inverse_bind) in skin.joints().zip(inverse) {
                joints.push(Joint {
                    node: *index
                        .get(&bone.index())
                        .ok_or("joint outside selected scene")?,
                    inverse_bind,
                });
            }
            let mut at = n.faces.start * 3;
            for primitive in node
                .mesh()
                .ok_or("skin without mesh")?
                .primitives()
                .filter(|p| p.mode() == gltf::mesh::Mode::Triangles)
            {
                let reader = primitive.reader(get);
                let count = reader.read_positions().ok_or("missing positions")?.len();
                let mut attrs = vec![[0u32; 16]; count];
                if primitive.attributes().any(|(sem, _)| {
                    matches!(
                        sem,
                        gltf::Semantic::Joints(2..) | gltf::Semantic::Weights(2..)
                    )
                }) {
                    return Err("at most eight joint influences are supported".into());
                }
                for set in 0..2 {
                    let pair = (reader.read_joints(set), reader.read_weights(set));
                    let (ids, weights) = match pair {
                        (Some(ids), Some(weights)) => (ids.into_u16(), weights.into_f32()),
                        (None, None) if set == 1 => break,
                        _ => return Err("missing JOINTS or WEIGHTS".into()),
                    };
                    if ids.len() != count || weights.len() != count {
                        return Err("skin attribute count mismatch".into());
                    }
                    for (i, (ids, weights)) in ids.zip(weights).enumerate() {
                        let attr = attrs.get_mut(i).ok_or("too many skin attributes")?;
                        for k in 0..4 {
                            let joint = first + ids[k] as usize;
                            if joint >= joints.len() || !weights[k].is_finite() || weights[k] < 0. {
                                return Err("invalid joint index or weight".into());
                            }
                            let word = set as usize * 8 + k;
                            attr[word] = u32::try_from(joint)?;
                            attr[word + 4] = weights[k].to_bits();
                        }
                    }
                }
                for attr in &mut attrs {
                    let slots = [4, 5, 6, 7, 12, 13, 14, 15];
                    let sum = slots.iter().map(|&i| f32::from_bits(attr[i])).sum::<f32>();
                    if sum <= 0. || !sum.is_finite() {
                        return Err("invalid weight sum".into());
                    }
                    for i in slots {
                        attr[i] = (f32::from_bits(attr[i]) / sum).to_bits();
                    }
                }
                let mut push = |i: u32| -> Result<()> {
                    influences[at] = *attrs.get(i as usize).ok_or("invalid skin vertex")?;
                    at += 1;
                    Ok(())
                };
                if let Some(indices) = reader.read_indices() {
                    for i in indices.into_u32() {
                        push(i)?;
                    }
                } else {
                    for i in 0..count {
                        push(i as u32)?;
                    }
                }
            }
        }
        let morph = morph::Morph::load(&source, buffers, nodes)?;
        let mut clips = vec![];
        for animation in doc.animations() {
            let mut clip = Clip {
                name: animation.name().unwrap_or("Clip").into(),
                duration: 0.,
                channels: vec![],
            };
            for channel in animation.channels() {
                let Some(&node) = index.get(&channel.target().node().index()) else {
                    continue;
                };
                let reader = channel.reader(get);
                let times: Vec<_> = reader.read_inputs().ok_or("missing key times")?.collect();
                if times.is_empty()
                    || times.iter().any(|v| !v.is_finite() || *v < 0.)
                    || times.windows(2).any(|w| w[0] >= w[1])
                {
                    return Err("invalid key times".into());
                }
                let xyz = |p: [f32; 3]| Vec3::from(p).extend(0.);
                let (property, values): (Property, Vec<Vec4>) = match reader
                    .read_outputs()
                    .ok_or("missing key values")?
                {
                    ReadOutputs::Translations(it) => (Property::Translation, it.map(xyz).collect()),
                    ReadOutputs::Scales(it) => (Property::Scale, it.map(xyz).collect()),
                    ReadOutputs::Rotations(it) => (
                        Property::Rotation,
                        it.into_f32().map(Vec4::from_array).collect(),
                    ),
                    ReadOutputs::MorphTargetWeights(it) => {
                        let range = morph.ranges[node].clone();
                        let interpolation = channel.sampler().interpolation();
                        let stride = if interpolation == Interpolation::CubicSpline {
                            3
                        } else {
                            1
                        };
                        let values: Vec<_> = it.into_f32().collect();
                        let count = range.len();
                        if count == 0
                            || values.len() != times.len() * stride * count
                            || values.iter().any(|v| !v.is_finite())
                        {
                            return Err("invalid morph weight keyframes".into());
                        }
                        // Group four scalar weights per sampler. Cubic tangents
                        // are interleaved per key, each with all target values.
                        for slot in (0..count).step_by(4) {
                            let len = (count - slot).min(4);
                            let keys = values
                                .chunks_exact(count)
                                .map(|all| {
                                    let mut v = [0.; 4];
                                    v[..len].copy_from_slice(&all[slot..slot + len]);
                                    Vec4::from_array(v)
                                })
                                .collect();
                            clip.channels.push(Channel {
                                node,
                                property: Property::Weights(range.start + slot, len),
                                times: times.clone(),
                                values: keys,
                                interpolation,
                            });
                        }
                        clip.duration = clip.duration.max(*times.last().unwrap());
                        continue;
                    }
                };
                let interpolation = channel.sampler().interpolation();
                let stride = if interpolation == Interpolation::CubicSpline {
                    3
                } else {
                    1
                };
                if fixed[node].is_some()
                    || values.len() != times.len() * stride
                    || values.iter().any(|v| !v.is_finite())
                    || (property == Property::Rotation
                        && values
                            .chunks_exact(stride)
                            .any(|v| v[stride / 2].length_squared() < 1e-10))
                {
                    return Err("invalid animation values".into());
                }
                clip.duration = clip.duration.max(*times.last().unwrap());
                clip.channels.push(Channel {
                    node,
                    property,
                    times,
                    values,
                    interpolation,
                });
            }
            if !clip.channels.is_empty() {
                clips.push(clip);
            }
        }
        if clips.is_empty() && joints.is_empty() && morph.targets.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            morph,
            clips,
            clip: 0,
            time: 0.,
            fade: None,
            source: Vec::new(),
            local: rest.clone(),
            rest,
            fixed,
            world: nodes.iter().map(|n| n.frame).collect(),
            axes: vec![Mat4::IDENTITY; nodes.len()],
            palette: vec![[0.; 16]; joints.len()],
            joints,
            influences,
            center: Vec3::ZERO,
            radius: 1.,
        }))
    }
    pub fn rest_position(&self, index: usize, p: Vec3) -> Vec3 {
        let p = p + self.morph.rest.get(index).copied().unwrap_or_default();
        let Some(a) = self.influences.get(index) else {
            return p;
        };
        let mut point = Vec3::ZERO;
        let mut used = false;
        for i in [0, 1, 2, 3, 8, 9, 10, 11] {
            let weight = f32::from_bits(a[i + 4]);
            if weight > 0. {
                let joint = &self.joints[a[i] as usize];
                point += (self.world[joint.node] * joint.inverse_bind).transform_point3(p) * weight;
                used = true;
            }
        }
        if used { point } else { p }
    }
    pub fn normalize(&mut self, center: Vec3, radius: f32) {
        self.center = center;
        self.radius = radius;
        self.morph.normalize(radius);
    }
    pub fn advance(&mut self, seconds: f32) {
        if !seconds.is_finite() || seconds <= 0. {
            return;
        }
        if let Some(clip) = self.clips.get(self.clip) {
            self.time = clip.tick(self.time, seconds);
        }
        if let Some(fade) = &mut self.fade {
            fade.elapsed += seconds;
            if let Some((index, time)) = &mut fade.outgoing {
                *time = self.clips[*index].tick(*time, seconds);
            }
            if fade.elapsed >= fade.duration {
                self.fade = None;
            }
        }
    }
    pub fn seek(&mut self, time: f32) {
        if let Some(clip) = self.clips.get(self.clip)
            && time.is_finite()
        {
            self.fade = None;
            self.time = time.clamp(0., clip.duration);
        }
    }
    pub fn next(&mut self, duration: f32) {
        if self.clips.is_empty() {
            return;
        }
        self.fade = if self.clips.len() > 1 && duration.is_finite() && duration > 0. {
            let outgoing = if self.fade.is_some() {
                self.sample_pose();
                self.source.clone_from(&self.local);
                self.morph.source.clone_from(&self.morph.current);
                None
            } else {
                self.source.resize(self.rest.len(), Pose::default());
                self.morph.source.resize(self.morph.current.len(), 0.);
                Some((self.clip, self.time))
            };
            Some(Fade {
                outgoing,
                elapsed: 0.,
                duration,
            })
        } else {
            None
        };
        self.clip = (self.clip + 1) % self.clips.len();
        self.time = 0.;
    }
    pub fn blend_progress(&self) -> Option<f32> {
        self.fade.as_ref().map(|fade| fade.elapsed / fade.duration)
    }
    fn sample_pose(&mut self) {
        let Some(clip) = self.clips.get(self.clip) else {
            return;
        };
        clip.sample(
            self.time,
            &self.rest,
            &mut self.local,
            &self.morph.defaults,
            &mut self.morph.current,
        );
        if let Some(fade) = &self.fade {
            if let Some((index, time)) = fade.outgoing {
                self.clips[index].sample(
                    time,
                    &self.rest,
                    &mut self.source,
                    &self.morph.defaults,
                    &mut self.morph.source,
                );
            }
            let t = fade.elapsed / fade.duration;
            if t == 0. {
                self.local.copy_from_slice(&self.source);
                self.morph.current.copy_from_slice(&self.morph.source);
                return;
            }
            let u = t * t * (3. - 2. * t);
            for (v, from) in self.morph.current.iter_mut().zip(&self.morph.source) {
                *v = from + (*v - from) * u;
            }
            for (pose, from) in self.local.iter_mut().zip(&self.source) {
                pose.position = from.position.lerp(pose.position, u);
                pose.scale = from.scale.lerp(pose.scale, u);
                pose.rotation = from.rotation.slerp(pose.rotation, u).normalize();
            }
        }
    }
    pub fn select_clip(&mut self, index: usize) -> Result<f32> {
        let duration = self
            .clips
            .get(index)
            .ok_or("clip index out of range")?
            .duration;
        self.clip = index;
        self.seek(0.);
        Ok(duration)
    }
    pub fn current(&self) -> Option<(&str, f32, f32)> {
        self.clips
            .get(self.clip)
            .map(|c| (c.name.as_str(), self.time, c.duration))
    }
    pub fn evaluate(&mut self, nodes: &[Node], edits: &[Gizmo], transforms: &mut [Mat4]) -> bool {
        self.sample_pose();
        let norm =
            Mat4::from_scale(Vec3::splat(1. / self.radius)) * Mat4::from_translation(-self.center);
        let denorm =
            Mat4::from_translation(self.center) * Mat4::from_scale(Vec3::splat(self.radius));
        for (i, node) in nodes.iter().enumerate() {
            let parent = node.parent.map_or(Mat4::IDENTITY, |p| self.world[p]);
            let global = parent * self.fixed[i].unwrap_or_else(|| self.local[i].matrix());
            let mut frame = global;
            frame.w_axis = ((global.w_axis.truncate() - self.center) / self.radius).extend(1.);
            self.axes[i] = frame;
            let mut edit = edits[i].pose;
            edit.position *= self.radius;
            // A skinned mesh edit acts on its final surface. Propagating
            // that same edit to descendant joints would apply it twice.
            self.world[i] = if node.skinned {
                global
            } else {
                global * edit.matrix()
            };
            transforms[i] = if node.skinned {
                if edits[i].pose == Pose::default() || frame.determinant() == 0. {
                    Mat4::IDENTITY
                } else {
                    frame * edits[i].pose.matrix() * frame.inverse()
                }
            } else {
                frame * edits[i].pose.matrix() * node.inverse
            };
        }
        let mut changed = false;
        for (dst, joint) in self.palette.iter_mut().zip(&self.joints) {
            let next =
                (norm * self.world[joint.node] * joint.inverse_bind * denorm).to_cols_array();
            if *dst != next {
                *dst = next;
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sampling_clamps_steps_and_scales_cubic_tangents() {
        let mut c = Channel {
            node: 0,
            property: Property::Translation,
            times: vec![1., 3.],
            values: vec![Vec4::ZERO, Vec4::X],
            interpolation: Interpolation::Step,
        };
        assert_eq!(c.sample(0.), Vec4::ZERO);
        assert_eq!(c.sample(2.99), Vec4::ZERO);
        assert_eq!(c.sample(3.), Vec4::X);
        c.interpolation = Interpolation::Linear;
        assert_eq!(c.sample(2.), Vec4::X * 0.5);
        c.interpolation = Interpolation::CubicSpline;
        c.values = vec![
            Vec4::ZERO,
            Vec4::ZERO,
            Vec4::X,
            Vec4::ZERO,
            Vec4::X,
            Vec4::ZERO,
        ];
        assert_eq!(c.sample(2.), Vec4::X * 0.75);
        assert_eq!(c.sample(4.), Vec4::X);
        c.property = Property::Rotation;
        c.values[1] = Vec4::W;
        assert!((c.sample(2.).length() - 1.).abs() < 1e-6);
    }

    #[test]
    fn both_clocks_advance_and_interruptions_preserve_the_visible_pose() {
        let mut scene = crate::model::load(std::path::Path::new("reed.glb")).unwrap();
        let mut rig = scene.rig.take().unwrap();
        rig.seek(0.5);
        rig.sample_pose();
        let first = rig.local.clone();
        rig.next(1.);
        rig.sample_pose();
        assert_eq!(rig.local, first);
        rig.advance(0.5);
        rig.sample_pose();
        // Outgoing Breeze reaches 32 degrees while Bow reaches -12.5.
        let angle = rig.local[2]
            .rotation
            .to_euler(glam::EulerRot::XYZ)
            .2
            .to_degrees();
        assert!((angle - 9.75).abs() < 0.001);
        let halfway = rig.local.clone();
        for _ in 0..5 {
            let visible = rig.local.clone();
            rig.next(0.25);
            rig.sample_pose();
            assert_eq!(rig.local, visible);
            rig.advance(0.05);
            rig.sample_pose();
        }
        assert_ne!(rig.local, halfway);
        rig.advance(0.3);
        assert!(rig.blend_progress().is_none());
        rig.sample_pose();
        let end = rig.local.clone();
        rig.seek(0.35);
        rig.sample_pose();
        for (a, b) in rig.local.iter().zip(end) {
            assert!(a.matrix().abs_diff_eq(b.matrix(), 1e-5));
        }
        rig.next(0.25);
        rig.seek(1.);
        assert!(rig.blend_progress().is_none());
        rig.sample_pose();
        assert!(
            (rig.local[2]
                .rotation
                .to_euler(glam::EulerRot::XYZ)
                .2
                .to_degrees()
                + 25.)
                .abs()
                < 0.001
        );
    }

    #[test]
    fn missing_channels_use_rest_values_and_rotation_takes_the_short_arc() {
        let mut model = crate::model::load(std::path::Path::new("reed.glb")).unwrap();
        let rig = model.rig.as_mut().unwrap();
        let rotation =
            |degrees: f32| Vec4::from_array(Quat::from_rotation_z(degrees.to_radians()).to_array());
        let key = |property, value| Channel {
            node: 2,
            property,
            times: vec![0.],
            values: vec![value],
            interpolation: Interpolation::Step,
        };
        rig.clips[0].channels = vec![
            key(Property::Translation, Vec4::new(2., 1.25, 0., 0.)),
            key(Property::Rotation, rotation(170.)),
        ];
        rig.clips[1].channels = vec![
            key(Property::Scale, Vec4::splat(3.)),
            key(Property::Rotation, rotation(-170.)),
        ];
        rig.next(1.);
        rig.advance(0.5);
        rig.sample_pose();
        let pose = rig.local[2];
        assert_eq!(pose.position, Vec3::new(1., 1.25, 0.));
        assert_eq!(pose.scale, Vec3::splat(2.));
        assert!((pose.rotation * Vec3::X).abs_diff_eq(-Vec3::X, 1e-5));
        rig.advance(0.5);
        rig.sample_pose();
        assert_eq!(rig.local[2].position, rig.rest[2].position);
    }

    #[test]
    #[ignore = "release CPU benchmark"]
    fn clip_cost() {
        let mut scene = crate::model::load(std::path::Path::new("reed.glb")).unwrap();
        let mut rig = scene.rig.take().unwrap();
        let edits: Vec<Gizmo> = (0..scene.nodes.len()).map(|_| Gizmo::default()).collect();
        let mut out = vec![Mat4::IDENTITY; scene.nodes.len()];
        let mut cases = [0., 0.35];
        if std::env::var_os("CLIP_REVERSE").is_some() {
            cases.reverse();
        }
        for seconds in cases {
            rig.clip = 0;
            rig.seek(0.);
            let mut samples = Vec::new();
            for batch in 0..120 {
                let start = std::time::Instant::now();
                for i in 0..300 {
                    if i % 30 == 15 {
                        rig.next(seconds);
                    }
                    rig.advance(1. / 60.);
                    std::hint::black_box(rig.evaluate(&scene.nodes, &edits, &mut out));
                    std::hint::black_box(&rig.palette);
                }
                if batch >= 20 {
                    samples.push(start.elapsed().as_secs_f64() * 1e9 / 300.);
                }
            }
            samples.sort_by(f64::total_cmp);
            println!("clip,{seconds},{:.2},{:.2}", samples[49], samples[94]);
        }
    }

    #[test]
    fn rest_pose_interpolation_parent_edits_and_clip_switch() {
        let mut scene = crate::model::load(std::path::Path::new("reed.glb")).unwrap();
        let mut rig = scene.rig.take().unwrap();
        let mut edits: Vec<Gizmo> = (0..4).map(|_| Gizmo::default()).collect();
        let mut out = vec![Mat4::IDENTITY; 4];
        assert_eq!(rig.current(), Some(("Breeze", 0., 4.)));
        assert!(rig.evaluate(&scene.nodes, &edits, &mut out));
        for m in &rig.palette {
            assert!(Mat4::from_cols_array(m).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        }
        assert!(!rig.evaluate(&scene.nodes, &edits, &mut out));
        assert!(
            rig.influences
                .iter()
                .any(|a| f32::from_bits(a[4]) > 0. && f32::from_bits(a[5]) > 0.)
        );
        rig.advance(0.5);
        rig.evaluate(&scene.nodes, &edits, &mut out);
        let axis = rig.axes[2].transform_vector3(Vec3::X);
        assert!((axis.y - 16f32.to_radians().sin()).abs() < 1e-5);
        let old = rig.axes[3].w_axis;
        edits[1].pose.position.x = 0.25;
        rig.evaluate(&scene.nodes, &edits, &mut out);
        assert!((rig.axes[3].w_axis.x - old.x - 0.25).abs() < 1e-5);
        edits[1].pose = Pose::default();
        rig.advance(3.5);
        assert_eq!(rig.current(), Some(("Breeze", 0., 4.)));
        rig.next(0.);
        assert_eq!(rig.current(), Some(("Bow", 0., 4.)));
        rig.advance(1.);
        rig.evaluate(&scene.nodes, &edits, &mut out);
        assert!(rig.axes[2].transform_vector3(Vec3::X).y < 0.);
    }
}
