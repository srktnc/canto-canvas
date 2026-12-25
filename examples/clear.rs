use canto_canvas::window::{self, Gpu, Scene};
struct Clear;
impl Scene for Clear {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, _: f32) {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.10,
                        g: 0.07,
                        b: 0.22,
                        a: 1.,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        gpu.queue.submit([encoder.finish()]);
    }
}
fn main() {
    window::run("Canto Canvas · Clear", |_| Clear).unwrap();
}
