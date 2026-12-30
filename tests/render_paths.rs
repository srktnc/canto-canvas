//! Opt-in rendering paths. Run with a storage-buffer capable GPU.
use canto_canvas::{
    paint::{Canvas, Color, SANS_FONT, glyphs::GlyphBatch},
    render::indirect::IndirectTiles,
    shader::viewport,
    text::{OutlineFace, ShapeCache, shape_paragraph},
    window::Gpu,
};

#[test]
fn shape_cache_keys_and_fallback_are_cluster_safe() {
    let face = OutlineFace::parse(SANS_FONT, 0).unwrap();
    assert!(face.axis(*b"wght").is_some());
    assert!(face.shape("text", f32::NAN).is_none());
    let mut cache = ShapeCache::new(face, 1);
    let first = cache.shape("Line", 14.).unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &first,
        &cache.shape("Line", 14.).unwrap()
    ));
    assert!(!std::sync::Arc::ptr_eq(
        &first,
        &cache.shape("Line", 15.).unwrap()
    ));
    assert!(!std::sync::Arc::ptr_eq(
        &first,
        &cache.shape("Line", 14.).unwrap()
    ));
    let text = "👩‍💻";
    let faces = [OutlineFace::parse(SANS_FONT, 0).unwrap()];
    let runs = shape_paragraph(&faces, text, 16.).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].source, 0..text.len());
    assert!(shape_paragraph(&faces, "\n", 14.).is_none());
}

#[test]
#[ignore = "requires GPU"]
fn compacted_indices_keep_partial_workgroup_and_painter_order() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut c, "order", 64, 64).unwrap();
    let mut tiles = vec![[3., 2., 4., 3., 1., 0., 1., 1.]; 129];
    tiles[1] = [-1., -1., 1., 1., 1., 0., 0., 1.];
    tiles[128] = [-1., -1., 1., 1., 0., 0.5, 0., 0.5];
    let scene = IndirectTiles::new(&gpu.device, &tiles).unwrap();
    let face = OutlineFace::parse(SANS_FONT, 0).unwrap();
    let run = face.shape("Ab", 18.).unwrap();
    let batch = GlyphBatch::new(
        &gpu.device,
        &gpu.queue,
        [64, 64],
        &face,
        18.,
        [(&run, [4., 30.], Color::white())],
    )
    .unwrap();
    let render = |compact: bool| {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        if compact {
            scene.cull(&mut encoder);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            scene.draw(&mut pass);
            batch.draw(&mut pass);
        }
        gpu.queue.submit([encoder.finish()]);
        canto_canvas::gpu::read_rgba(&gpu, &target).unwrap()
    };
    let reference = render(false);
    assert!(matches!(reference[..4], [127..=128, 127..=128, 0, 255]));
    assert!(reference.as_chunks::<4>().0.iter().any(|p| p[2] > 0));
    assert!(reference == render(true));
}
