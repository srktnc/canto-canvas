#[cfg(test)]
use super::Canvas;
use super::Gpu;
pub use canto_paint::{create_viewport, viewport};

pub(super) const BINDINGS: &str = r#"
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var source_sampler: sampler;
fn sample_source(uv: vec2f) -> vec4f {
    return textureSampleLevel(source, source_sampler, uv, 0.);
}
"#;
/// Animated gradient mesh and procedural particles for Shader::new.
pub const MESH: &str = include_str!("mesh.wgsl");
/// Displacement, refraction and bloom for Shader::sampled.
pub const LIQUID: &str = include_str!("liquid.wgsl");

/// Replace the pixels of a viewport with one tightly packed RGBA8 frame.
pub fn upload_rgba(gpu: &Gpu, texture: &wgpu::Texture, pixels: &[u8]) -> Result<(), String> {
    let width = texture.width();
    let height = texture.height();
    if texture.format() != wgpu::TextureFormat::Rgba8Unorm
        || texture.dimension() != wgpu::TextureDimension::D2
        || texture.depth_or_array_layers() != 1
        || texture.sample_count() != 1
        || !texture.usage().contains(wgpu::TextureUsages::COPY_DST)
        || pixels.len() as u64 != u64::from(width) * u64::from(height) * 4
    {
        return Err("expected one tightly packed frame matching the RGBA8 viewport".into());
    }
    gpu.queue.write_texture(
        texture.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        texture.size(),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Shader, ShaderParams};
    #[test]
    #[ignore = "requires a GPU adapter"]
    fn sampled_material_and_transactional_reload() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut canvas = Canvas::new(&gpu);
        let input = viewport(&gpu, &mut canvas, "video", 48, 32).unwrap();
        let output = viewport(&gpu, &mut canvas, "glass", 48, 32).unwrap();
        assert!(upload_rgba(&gpu, &input, &[0; 4]).is_err());
        upload_rgba(&gpu, &input, &[67; 48 * 32 * 4]).unwrap();
        let mut pass = Shader::sampled(
            &gpu,
            "fn shade(uv:vec2f)->vec4f{return sample_source(uv);}",
            format,
            &input,
        )
        .unwrap();
        let params = ShaderParams::default();
        assert!(pass.render(&gpu, &input, params).is_err());
        assert!(pass.reload(&gpu, "invalid WGSL").is_err());
        pass.render(&gpu, &output, params).unwrap();
        assert_eq!(
            canto_gpu::read_rgba(&gpu, &output).unwrap(),
            vec![67; 48 * 32 * 4]
        );
        Shader::new(&gpu, MESH, format)
            .unwrap()
            .render(&gpu, &input, params)
            .unwrap();
        pass.reload(&gpu, LIQUID).unwrap();
        pass.render(&gpu, &output, params).unwrap();
        let pixels = canto_gpu::read_rgba(&gpu, &output).unwrap();
        assert_ne!(pixels, canto_gpu::read_rgba(&gpu, &input).unwrap());
        assert!(pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }
}
