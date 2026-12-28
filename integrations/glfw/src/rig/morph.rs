//! Store deltas once per source vertex. A draw vertex maps to its source index.
use super::Node;
use canto_host::Result;
use glam::{Mat4, Vec3};
use std::ops::Range;

#[derive(Default)]
pub struct Morph {
    pub ranges: Vec<Range<usize>>,
    pub defaults: Vec<f32>,
    pub current: Vec<f32>,
    pub source: Vec<f32>,
    // Each GPU target stores first delta and weight bits.
    pub targets: Vec<[u32; 2]>,
    pub indices: Vec<u32>,
    pub deltas: Vec<[f32; 12]>,
    pub rest: Vec<Vec3>,
}

impl Morph {
    pub fn load(
        source: &[gltf::Node<'_>],
        buffers: &[gltf::buffer::Data],
        nodes: &[Node],
    ) -> Result<Self> {
        let mut result = Self::default();
        for n in nodes {
            let start = result.targets.len();
            result.ranges.push(start..start);
            let node = &source[n.source];
            let Some(mesh) = node.mesh() else { continue };
            if n.faces.is_empty() {
                continue;
            }
            let mut primitives = mesh
                .primitives()
                .filter(|p| p.mode() == gltf::mesh::Mode::Triangles)
                .peekable();
            let count = primitives
                .peek()
                .ok_or("missing primitive")?
                .morph_targets()
                .len();
            if count == 0 && primitives.clone().all(|p| p.morph_targets().len() == 0) {
                continue;
            }
            let first = n.faces.start * 3;
            let expanded = n.faces.len() * 3;
            if first + expanded > 128 * 1024 * 1024 / 4 {
                return Err("morph index stream exceeds 128 MiB".into());
            }
            result.indices.resize(first, 0);
            let stride = primitives
                .clone()
                .try_fold(0usize, |total, p| {
                    total.checked_add(p.get(&gltf::Semantic::Positions)?.count())
                })
                .filter(|n| *n > 0)
                .ok_or("invalid morph source count")?;
            if count == 0 || count > (128 * 1024 * 1024 / 48 - result.deltas.len()) / stride {
                return Err("inconsistent targets or morph buffer exceeds 128 MiB".into());
            }
            let defaults = node.weights().or_else(|| mesh.weights());
            if defaults.is_some_and(|v| v.len() != count || v.iter().any(|w| !w.is_finite())) {
                return Err("invalid default morph weights".into());
            }
            let base = result.deltas.len();
            result.deltas.resize(base + stride * count, [0.; 12]);
            for t in 0..count {
                let w = defaults.map_or(0., |v| v[t]);
                result.defaults.push(w);
                result
                    .targets
                    .push([(base + t * stride) as u32, w.to_bits()]);
            }
            *result.ranges.last_mut().unwrap() = start..start + count;
            let world = if n.skinned { Mat4::IDENTITY } else { n.frame };
            let normals = if world.determinant() == 0. {
                Mat4::IDENTITY
            } else {
                world.inverse().transpose()
            };
            let mut offset = 0;
            for primitive in primitives {
                if primitive.morph_targets().len() != count {
                    return Err("inconsistent target count".into());
                }
                let reader = primitive.reader(|b| Some(&buffers[b.index()]));
                let vertices = reader.read_positions().ok_or("missing positions")?.len();
                if let Some(indices) = reader.read_indices() {
                    for i in indices.into_u32() {
                        if i as usize >= vertices {
                            return Err("invalid morph index".into());
                        }
                        result.indices.push(offset as u32 + i);
                    }
                } else {
                    result
                        .indices
                        .extend(offset as u32..(offset + vertices) as u32);
                }
                for (t, (position, normal, tangent)) in reader.read_morph_targets().enumerate() {
                    for (component, values) in [position, normal, tangent].into_iter().enumerate() {
                        let Some(values) = values else { continue };
                        if values.len() != vertices {
                            return Err("invalid morph attribute count".into());
                        }
                        let matrix = if component == 1 { normals } else { world };
                        for (i, value) in values.enumerate() {
                            let delta = matrix.transform_vector3(Vec3::from(value));
                            if !delta.is_finite() {
                                return Err("non-finite morph delta".into());
                            }
                            let dst = &mut result.deltas[base + t * stride + offset + i];
                            dst[component * 4..component * 4 + 3]
                                .copy_from_slice(&delta.to_array());
                        }
                    }
                }
                offset += vertices;
            }
            if offset != stride || result.indices.len() != first + expanded {
                return Err("morph vertex count mismatch".into());
            }
            for t in 0..count {
                let w = result.defaults[start + t];
                if w == 0. {
                    continue;
                }
                result.rest.resize(first + expanded, Vec3::ZERO);
                for (i, p) in result.rest[first..].iter_mut().enumerate() {
                    let src = result.indices[first + i] as usize;
                    *p += Vec3::from_slice(&result.deltas[base + t * stride + src]) * w;
                }
            }
        }
        result.current = result.defaults.clone();
        Ok(result)
    }
    pub fn normalize(&mut self, radius: f32) {
        self.rest = Vec::new();
        for delta in &mut self.deltas {
            for v in &mut delta[..3] {
                *v /= radius;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{gizmo::Gizmo, model};
    use glam::Mat4;
    use std::path::Path;
    #[test]
    fn defaults_per_instance_and_interrupted_fades() {
        let static_scene = model::load(Path::new("bud.glb")).unwrap();
        let static_rig = static_scene.rig.unwrap();
        assert_eq!(static_rig.current(), None);
        assert_eq!(static_rig.morph.current, [0., 1., 1., 0.]);
        assert!(static_rig.palette.is_empty());
        let mut scene = model::load(Path::new("bloom.glb")).unwrap();
        let rig = scene.rig.as_mut().unwrap();
        let edits: Vec<_> = scene.nodes.iter().map(|_| Gizmo::default()).collect();
        let mut out = vec![Mat4::IDENTITY; edits.len()];
        assert_eq!(rig.morph.defaults, [0., 0., 0.4, 0.]);
        assert_eq!(rig.morph.indices.len(), 23040);
        assert_eq!(rig.morph.deltas.len(), 4 * 81 * 24);
        assert_eq!(rig.morph.targets[2][0], 2 * 81 * 24);
        assert_eq!(rig.morph.ranges[0], 0..2);
        assert_eq!(rig.morph.ranges[4], 2..4);
        rig.seek(0.5);
        rig.evaluate(&scene.nodes, &edits, &mut out);
        assert_eq!(rig.morph.current, [0.5, 0., 0., 0.5]);
        rig.next(1.);
        rig.advance(0.5);
        rig.evaluate(&scene.nodes, &edits, &mut out);
        assert_eq!(rig.morph.current, [0.5, 0.25, 0.25, 0.]);
        rig.next(1.);
        rig.evaluate(&scene.nodes, &edits, &mut out);
        assert_eq!(rig.morph.current, [0.5, 0.25, 0.25, 0.]);
        rig.seek(2.);
        rig.evaluate(&scene.nodes, &edits, &mut out);
        assert_eq!(rig.morph.current, [0., 1., 1., 0.]);
    }
}
