use super::{Egui, H, Scene, W, w30};
use vello_common::{
    kurbo::{Affine, BezPath, Rect, RoundedRect, Shape},
    peniko::Color,
};
use vello_gpu::{
    RenderSize, RenderTarget, RenderTargetConfig, Renderer, Resources, TextureBindings,
};

pub struct Vello {
    renderer: Renderer,
    resources: Resources,
    view: w30::TextureView,
    depth: w30::TextureView,
    drawing: vello_gpu::Scene,
    path: BezPath,
}
impl Vello {
    pub fn new(host: &Egui) -> Self {
        let (width, height) = (W as u16, H as u16);
        let (renderer, resources) = Renderer::new(
            &host.gpu,
            &host.queue,
            &RenderTargetConfig {
                width,
                height,
                format: host.target.format(),
            },
        );
        let view = host.target.create_view(&Default::default());
        let depth = renderer.create_depth_texture_view(&RenderSize { width, height });
        Self {
            renderer,
            resources,
            view,
            depth,
            drawing: vello_gpu::Scene::new(width, height),
            path: RoundedRect::new(0., 0., 26., 23., 5.).to_path(0.05),
        }
    }
    pub fn draw(&mut self, host: &Egui, scene: Scene, count: usize, frame: usize) {
        self.drawing.reset();
        self.drawing.set_paint(Color::from_rgb8(0, 0, 0));
        self.drawing
            .fill_rect(&Rect::new(0., 0., W as f64, H as f64));
        self.drawing.set_paint(Color::from_rgb8(174, 153, 255));
        scene.tiles(count, frame, |x, y| {
            self.drawing
                .set_transform(Affine::translate((x as f64, y as f64)));
            self.drawing.fill_path(&self.path)
        });
        let mut encoder = host.gpu.create_command_encoder(&Default::default());
        self.renderer
            .render(
                &self.drawing,
                &mut self.resources,
                &mut encoder,
                RenderTarget {
                    view: &self.view,
                    depth_view: Some(&self.depth),
                },
                &TextureBindings::new(),
                Default::default(),
            )
            .unwrap();
        host.queue.submit([encoder.finish()]);
        host.gpu.poll(w30::PollType::wait_indefinitely()).unwrap();
    }
}
