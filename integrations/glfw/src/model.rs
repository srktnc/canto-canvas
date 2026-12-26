use canto_host::Result;
use glam::{Mat4, Vec2, Vec3};
use std::path::Path;

pub type Triangle = [Vec3; 3];

fn visit(
    node: gltf::Node<'_>,
    parent: Mat4,
    buffers: &[gltf::buffer::Data],
    out: &mut Vec<Triangle>,
) -> Result<()> {
    let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if let Some(mesh) = node.mesh() {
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
            let (faces, tail) = indices.as_chunks::<3>();
            if !tail.is_empty() {
                return Err("incomplete triangle indices".into());
            }
            for face in faces {
                let mut triangle = [Vec3::ZERO; 3];
                for (point, &index) in triangle.iter_mut().zip(face) {
                    *point = *vertices.get(index as usize).ok_or("invalid vertex index")?;
                }
                out.push(triangle);
            }
        }
    }
    for child in node.children() {
        visit(child, world, buffers, out)?;
    }
    Ok(())
}

pub fn load(path: &Path) -> Result<Vec<Triangle>> {
    let asset = gltf::Gltf::open(path)?;
    let buffers = gltf::import_buffers(&asset.document, path.parent(), asset.blob)?;
    let scene = asset
        .document
        .default_scene()
        .or_else(|| asset.document.scenes().next())
        .ok_or("missing scene")?;
    let mut faces = Vec::new();
    for node in scene.nodes() {
        visit(node, Mat4::IDENTITY, &buffers, &mut faces)?;
    }
    let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &p in faces.iter().flatten() {
        min = min.min(p);
        max = max.max(p);
    }
    let center = (min + max) * 0.5;
    let radius = faces
        .iter()
        .flatten()
        .map(|p| p.distance(center))
        .fold(0., f32::max);
    if !radius.is_finite() || radius == 0. {
        return Err("no drawable triangles".into());
    }
    for p in faces.iter_mut().flatten() {
        *p = (*p - center) / radius;
    }
    Ok(faces)
}

// Intersect a camera ray with both sides of every triangle, retaining the nearest hit.
pub fn pick(faces: &[Triangle], camera: Mat4, cursor: Vec2) -> Option<usize> {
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
    selected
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
    let faces = load(Path::new("tetrahedron.gltf")).unwrap();
    assert_eq!(faces.len(), 4);
    assert!(faces.iter().flatten().all(|p| p.length() <= 1.00001));
    assert!(faces[0][0].x < 0. && faces[0][1].x > 0.);
}
