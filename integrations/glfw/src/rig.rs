//! Local glTF TRS clips and linear blend skinning in normalized scene space.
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
struct Joint {
    node: usize,
    inverse_bind: Mat4,
}

pub struct Rig {
    clips: Vec<Clip>,
    clip: usize,
    time: f32,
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
        if !skinned && doc.animations().next().is_none() {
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
                    ReadOutputs::MorphTargetWeights(_) => continue,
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
        if clips.is_empty() && joints.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            clips,
            clip: 0,
            time: 0.,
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
    }
    pub fn advance(&mut self, seconds: f32) {
        if let Some(clip) = self.clips.get(self.clip)
            && clip.duration > 0.
        {
            self.time = (self.time + seconds).rem_euclid(clip.duration);
        }
    }
    pub fn seek(&mut self, time: f32) {
        if let Some(clip) = self.clips.get(self.clip) {
            self.time = time.clamp(0., clip.duration);
        }
    }
    pub fn next(&mut self) {
        if !self.clips.is_empty() {
            self.clip = (self.clip + 1) % self.clips.len();
            self.time = 0.;
        }
    }
    pub fn current(&self) -> Option<(&str, f32, f32)> {
        self.clips
            .get(self.clip)
            .map(|c| (c.name.as_str(), self.time, c.duration))
    }
    pub fn evaluate(&mut self, nodes: &[Node], edits: &[Gizmo], transforms: &mut [Mat4]) -> bool {
        self.local.copy_from_slice(&self.rest);
        if let Some(clip) = self.clips.get(self.clip) {
            for channel in &clip.channels {
                let p = &mut self.local[channel.node];
                let v = channel.sample(self.time);
                match channel.property {
                    Property::Translation => p.position = v.truncate(),
                    Property::Scale => p.scale = v.truncate(),
                    Property::Rotation => p.rotation = Quat::from_array(v.to_array()).normalize(),
                }
            }
        }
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
        rig.next();
        assert_eq!(rig.current(), Some(("Bow", 0., 4.)));
        rig.advance(1.);
        rig.evaluate(&scene.nodes, &edits, &mut out);
        assert!(rig.axes[2].transform_vector3(Vec3::X).y < 0.);
    }
}
