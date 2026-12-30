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
    let t = viewport(&gpu, &mut canvas, "coverage", 1280, 800).unwrap();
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
    let mut list = canto_canvas::paint::DisplayList::default();
    for i in 0..180 {
        list.label(
            canto_canvas::Rect::new((i % 6) as f32 * 210., (i / 6) as f32 * 26., 205., 24.),
            "Inspector • Transform",
            14.,
            Color::white(),
            canto_canvas::paint::Align::Left,
        );
    }
    let mut times = [Vec::new(), Vec::new()];
    for i in 0..110 {
        for side in [i % 2, 1 - i % 2] {
            let start = std::time::Instant::now();
            if side == 0 {
                canvas.frame(&gpu, &t, 1., |c, _| list.replay(c).unwrap());
            } else {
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
            }
            let cpu = start.elapsed().as_nanos();
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();

            let elapsed = start.elapsed().as_nanos();
            if i == 0 {
                let pixels = canto_canvas::gpu::read_rgba(&gpu, &t).unwrap();
                assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 0));
                if side == 1 {
                    reference = pixels;
                }
            }
            if i == 1 && side == 1 {
                assert!(canto_canvas::gpu::read_rgba(&gpu, &t).unwrap() == reference);
            }
            if i >= 10 {
                times[side].push((cpu, elapsed));
            }
        }
    }
    println!("path,labels,cpu_p50_ns,p50_ns,p95_ns");
    for (path, mut values) in ["display", "coverage"].into_iter().zip(times) {
        values.sort_unstable();
        let cpu = values[49].0;
        values.sort_unstable_by_key(|s| s.1);
        println!("{path},180,{cpu},{},{}", values[49].1, values[94].1);
    }
}
