//! One textured plane under a projective transform, with matching inverse input.
use super::{Gpu, Shader};

/// A normalized homography. Input UV and output viewport fractions both use
/// a top-left origin. Outputs outside the viewport are clipped by the GPU.
#[derive(Debug, Clone, Copy)]
pub struct PlaneMap([f32; 8]);
impl PlaneMap {
    /// Supply the homogeneous (x,y,w) positions of the top-left, top-right
    /// and bottom-left corners, before perspective division, in viewport units.
    pub fn from_basis([origin, right, bottom]: [[f32; 3]; 3], hide_back: bool) -> Option<Self> {
        let [x, y, w] = origin;
        let [a, b, d] = right;
        let [c, e, f] = bottom;
        if w.min(d).min(f).min(d + f - w) <= 1e-5 {
            return None;
        }
        let m = [a - x, c - x, x, b - y, e - y, y, d - w, f - w].map(|n| n / w);
        let [a, b, c, d, e, f, g, h] = m;
        let det = a * (e - f * h) - b * (d - f * g) + c * (d * h - e * g);
        if !m.iter().all(|n| n.is_finite())
            || !det.is_finite()
            || det.abs() < 1e-8
            || (hide_back && det < 0.)
        {
            return None;
        }
        Some(Self(m))
    }
    /// Return local texture UV for a point inside the visible quad.
    pub fn unproject(self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let inside = |n| (0.0..1.).contains(&n);
        if !inside(x) || !inside(y) {
            return None;
        }
        let [a, b, c, d, e, f, g, h] = self.0;
        let (a, b, d, e) = (a - x * g, b - x * h, d - y * g, e - y * h);
        let det = a * e - b * d;
        if det.abs() < 1e-8 {
            return None;
        }
        let u = ((x - c) * e - (y - f) * b) / det;
        let v = ((y - f) * a - (x - c) * d) / det;
        (inside(u) && inside(v)).then_some([u, v])
    }
}

/// A host-provided plane texture and a reusable GPU projection pipeline.
/// Each render clears its target to transparent for subsequent compositing.
pub struct MappedPlane(Shader);
impl MappedPlane {
    pub fn new(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        source: &wgpu::Texture,
    ) -> Result<Self, String> {
        Shader::validate_source(source)?;
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Canto mapped plane"),
                source: wgpu::ShaderSource::Wgsl(include_str!("plane_map.wgsl").into()),
            });
        let mut pass = Shader::with_source(gpu, format, &module, None, source)?;
        pass.source = Some(source.clone());
        Ok(Self(pass))
    }
    pub fn render(&self, gpu: &Gpu, target: &wgpu::Texture, map: PlaneMap) -> Result<(), String> {
        self.0
            .draw(gpu, target, map.0, (6, 1), wgpu::Color::TRANSPARENT)
    }
}
