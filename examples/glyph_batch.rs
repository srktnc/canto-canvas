use canto_canvas::{
    paint::Canvas,
    paint::{Color, SANS_FONT, glyphs::GlyphBatch},
    shader::viewport,
    text::OutlineFace,
    window::Gpu,
};
fn main() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&gpu);
    let t = viewport(&gpu, &mut canvas, "indirect", 1280, 800).unwrap();
    let face = OutlineFace::parse(SANS_FONT, 0).unwrap();
    let run = face.shape("Inspector • Transform", 14.).unwrap();
    let scene = GlyphBatch::new(
        &gpu.device,
        &gpu.queue,
        [1280, 800],
        &face,
        14.,
        (0..180).map(|i| {
            (
                &run,
                [(i % 6) as f32 * 210., (i / 6) as f32 * 26. + 20.],
                Color::white(),
            )
        }),
    )
    .unwrap();
    let view = t.create_view(&Default::default());
    let mut reference = Vec::new();
    let mut values = vec![];
    for i in 0..110 {
        let start = std::time::Instant::now();
        let mut encoder = gpu.device.create_command_encoder(&Default::default());

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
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
        }
        gpu.queue.submit([encoder.finish()]);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        if i == 0 {
            reference = canto_canvas::gpu::read_rgba(&gpu, &t).unwrap();
            assert!(reference.as_chunks::<4>().0.iter().any(|p| p[0] > 0));
        }
        if i == 1 {
            assert!(canto_canvas::gpu::read_rgba(&gpu, &t).unwrap() == reference);
        }
        if i >= 10 {
            values.push(start.elapsed().as_nanos());
        }
    }
    values.sort_unstable();
    println!("labels,p50_ns,p95_ns\n180,{},{}", values[49], values[94]);
}
