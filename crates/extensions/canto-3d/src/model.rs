use crate::Result;
use glam::{Mat4, Vec2, Vec3};
use std::path::Path;

pub type Triangle = [Vec3; 3];

pub struct Node {
    pub source: usize,
    pub skinned: bool,
    pub name: String,
    pub parent: Option<usize>,
    pub faces: std::ops::Range<usize>,
    // Local axes and pivot in the normalized, unedited scene.
    pub frame: Mat4,
    pub inverse: Mat4,
}

#[derive(Default)]
pub struct Scene {
    pub rig: Option<crate::rig::Rig>,
    pub nodes: Vec<Node>,
    pub materials: crate::material::Materials,
    pub faces: Vec<Triangle>,
    pub normals: Vec<Vec3>,
}
impl Scene {
    pub fn single(faces: Vec<Triangle>) -> Self {
        Self {
            rig: None,
            materials: Default::default(),
            normals: Vec::new(),
            nodes: vec![Node {
                source: 0,
                skinned: false,
                name: "Octahedron".into(),
                parent: None,
                faces: 0..faces.len(),
                frame: Mat4::IDENTITY,
                inverse: Mat4::IDENTITY,
            }],
            faces,
        }
    }

    // Ray parameters are comparable across nodes because both clip
    // endpoints are transformed, without normalizing the direction.
    pub fn pick(&self, transforms: &[Mat4], camera: Mat4, cursor: Vec2) -> Option<(usize, usize)> {
        let mut nearest = 1.;
        let mut hit = None;
        for (index, node) in self.nodes.iter().enumerate() {
            if node.faces.is_empty() {
                continue;
            }
            if let Some((face, depth)) = pick_depth(
                &self.faces[node.faces.clone()],
                camera * transforms[index],
                cursor,
            ) && depth < nearest
            {
                nearest = depth;
                hit = Some((index, node.faces.start + face));
            }
        }
        hit
    }
}

fn visit(
    node: gltf::Node<'_>,
    parent: Mat4,
    buffers: &[gltf::buffer::Data],
    out: &mut Scene,
    parent_id: Option<usize>,
    depth: usize,
) -> Result<()> {
    let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if depth >= 128 || out.nodes.len() >= 65536 || !world.is_finite() {
        return Err("invalid or excessively deep glTF hierarchy".into());
    }
    let id = out.nodes.len();
    let start = out.faces.len();
    out.nodes.push(Node {
        source: node.index(),
        skinned: node.skin().is_some(),
        name: node
            .name()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Node {}", node.index())),
        parent: parent_id,
        faces: start..start,
        frame: world,
        inverse: Mat4::IDENTITY,
    });
    if let Some(mesh) = node.mesh() {
        // A skin supplies its own joint-to-world mapping.
        let world = if node.skin().is_some() {
            Mat4::IDENTITY
        } else {
            world
        };
        for primitive in mesh
            .primitives()
            .filter(|p| p.mode() == gltf::mesh::Mode::Triangles)
        {
            let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
            let vertices: Vec<_> = reader
                .read_positions()
                .ok_or("missing positions")?
                .map(|p| world.transform_point3(Vec3::from(p)))
                .collect();
            let indices: Vec<_> = reader
                .read_indices()
                .map(|i| i.into_u32().collect())
                .unwrap_or_else(|| (0..vertices.len() as u32).collect());
            let material = primitive.material();
            let pbr = material.pbr_metallic_roughness();
            let sets = [
                pbr.base_color_texture().map(|t| t.tex_coord()),
                pbr.metallic_roughness_texture().map(|t| t.tex_coord()),
                material.normal_texture().map(|t| t.tex_coord()),
            ];
            let mut coords = [None, None, None];
            for (slot, set) in coords.iter_mut().zip(sets) {
                if let Some(set) = set {
                    let uv: Vec<_> = reader
                        .read_tex_coords(set)
                        .ok_or("missing texture coordinates")?
                        .into_f32()
                        .collect();
                    if uv.len() != vertices.len() {
                        return Err("UV and position count mismatch".into());
                    }
                    *slot = Some(uv);
                }
            }
            // Morph deltas must be added in the same basis as the original
            // attributes. Normalizing the base first loses nonuniform scale.
            let morph = primitive.morph_targets().len() != 0;
            let direction = |v: Vec3| if morph { v } else { v.normalize_or_zero() };
            let det = world.determinant();
            if det != 0.
                && let Some(normals) = reader.read_normals()
            {
                let normal_matrix = world.inverse().transpose();
                let normals: Vec<_> = normals
                    .map(|n| direction(normal_matrix.transform_vector3(Vec3::from(n))))
                    .collect();
                if normals.len() != vertices.len() {
                    return Err("normal count mismatch".into());
                }
                out.normals.resize(out.faces.len() * 3, Vec3::ZERO);
                for &j in &indices {
                    out.normals
                        .push(*normals.get(j as usize).ok_or("invalid normal index")?);
                }
            }
            let tangents = reader.read_tangents().map(|values| {
                values
                    .map(|t| {
                        direction(world.transform_vector3(Vec3::new(t[0], t[1], t[2])))
                            .extend(t[3] * det.signum())
                            .to_array()
                    })
                    .collect()
            });
            out.materials.add(material, &indices, coords, tangents)?;
            let (faces, tail) = indices.as_chunks::<3>();
            if !tail.is_empty() {
                return Err("incomplete triangle indices".into());
            }
            for face in faces {
                let mut triangle = [Vec3::ZERO; 3];
                for (point, &index) in triangle.iter_mut().zip(face) {
                    *point = *vertices.get(index as usize).ok_or("invalid vertex index")?;
                }
                out.faces.push(triangle);
            }
        }
    }
    out.nodes[id].faces.end = out.faces.len();
    for child in node.children() {
        visit(child, world, buffers, out, Some(id), depth + 1)?;
    }
    Ok(())
}

pub fn load(path: &Path) -> Result<Scene> {
    let asset = gltf::Gltf::open(path)?;
    let buffers = gltf::import_buffers(&asset.document, path.parent(), asset.blob)?;
    let scene = asset
        .document
        .default_scene()
        .or_else(|| asset.document.scenes().next())
        .ok_or("missing scene")?;
    let mut scene_data = Scene::default();
    for node in scene.nodes() {
        visit(node, Mat4::IDENTITY, &buffers, &mut scene_data, None, 0)?;
    }
    scene_data
        .materials
        .load(&asset.document, path.parent(), &buffers)?;
    let mut rig = crate::rig::Rig::load(
        &asset.document,
        &buffers,
        &scene_data.nodes,
        scene_data.faces.len(),
    )?;
    let faces = &mut scene_data.faces;
    let rest = || {
        faces
            .iter()
            .flatten()
            .enumerate()
            .map(|(i, &p)| rig.as_ref().map_or(p, |r| r.rest_position(i, p)))
    };
    let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in rest() {
        if !p.is_finite() {
            return Err("invalid rest point".into());
        }
        min = min.min(p);
        max = max.max(p);
    }
    let center = (min + max) * 0.5;
    let radius = rest().map(|p| p.distance(center)).fold(0., f32::max);
    if !radius.is_finite() || radius == 0. {
        return Err("no drawable triangles".into());
    }
    if let Some(r) = &mut rig {
        r.normalize(center, radius);
    }
    scene_data.rig = rig;
    for p in faces.iter_mut().flatten() {
        *p = (*p - center) / radius;
    }
    for node in &mut scene_data.nodes {
        let pivot = (node.frame.w_axis.truncate() - center) / radius;
        node.frame.w_axis = pivot.extend(1.);
        // Collapsed source axes have no inverse. Still allow moving the
        // baked mesh about its origin using scene-aligned handles.
        if node.frame.determinant() == 0. || !node.frame.inverse().is_finite() {
            node.frame = Mat4::from_translation(pivot);
        }
        node.inverse = node.frame.inverse();
    }
    Ok(scene_data)
}

// Intersect a camera ray with both sides of every triangle, retaining the nearest hit.
#[cfg(test)]
pub fn pick(faces: &[Triangle], camera: Mat4, cursor: Vec2) -> Option<usize> {
    pick_depth(faces, camera, cursor).map(|(face, _)| face)
}
fn pick_depth(faces: &[Triangle], camera: Mat4, cursor: Vec2) -> Option<(usize, f32)> {
    let inv = camera.inverse();
    let start = inv.project_point3(cursor.extend(0.));
    let ray = inv.project_point3(cursor.extend(1.)) - start;
    let mut best = 1.;
    let mut selected = None;
    for (index, &[a, b, c]) in faces.iter().enumerate() {
        let (ab, ac) = (b - a, c - a);
        let p = ray.cross(ac);
        let det = ab.dot(p);
        if det.abs() < 1e-8 {
            continue;
        }
        let origin = start - a;
        let u = origin.dot(p) / det;
        let q = origin.cross(ab);
        let v = ray.dot(q) / det;
        let depth = ac.dot(q) / det;
        if u >= 0. && v >= 0. && u + v <= 1. && depth >= 0. && depth < best {
            best = depth;
            selected = Some(index);
        }
    }
    selected.map(|i| (i, best))
}

#[test]
fn nearest_face() {
    let far = [Vec3::Z, Vec3::X + Vec3::Z, Vec3::Y + Vec3::Z].map(|p| p * 0.8);
    let near = far.map(|p| p - Vec3::Z * 0.5);
    assert_eq!(
        pick(&[far, near], Mat4::IDENTITY, Vec2::splat(0.2)),
        Some(1)
    );
    assert_eq!(pick(&[near], Mat4::IDENTITY, Vec2::splat(-0.2)), None);
}

#[test]
fn indexed_gltf_fits_unit_sphere() {
    let faces = load(&crate::fixture("tetrahedron.gltf")).unwrap().faces;
    assert_eq!(faces.len(), 4);
    assert!(faces.iter().flatten().all(|p| p.length() <= 1.00001));
    assert!(faces[0][0].x < 0. && faces[0][1].x > 0.);
}
