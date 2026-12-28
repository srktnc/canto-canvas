use super::{H, Scene, W};
use objc2::rc::Retained;
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use skia_safe::{
    AlphaType, Color, ColorType, ImageInfo, Paint, Rect, Surface,
    gpu::{
        self,
        graphite::{self, mtl},
    },
};

pub struct Graphite {
    // The Skia surface must be destroyed before its recorder and context.
    surface: Surface,
    recorder: graphite::Recorder,
    context: graphite::Context,
    info: ImageInfo,
    paint: Paint,
}
impl Graphite {
    pub fn new(adapter: &str) -> Self {
        let device = MTLCreateSystemDefaultDevice().unwrap();
        assert_eq!(device.name().to_string(), adapter);
        let queue = device.newCommandQueue().unwrap();
        // SAFETY: both pointers are live Metal objects. The backend retains them.
        let backend = unsafe {
            mtl::BackendContext::new(
                Retained::as_ptr(&device).cast_mut().cast(),
                Retained::as_ptr(&queue).cast_mut().cast(),
            )
        };
        let mut context = mtl::context_factory::make_metal(&backend, None).unwrap();
        let mut recorder = context.make_recorder(None).unwrap();
        let info = ImageInfo::new(
            (W as i32, H as i32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            None,
        );
        let surface = graphite::surfaces::render_target(
            &mut recorder,
            &info,
            gpu::Mipmapped::No,
            None,
            Some("tiles"),
        )
        .unwrap();
        let mut paint = Paint::default();
        paint
            .set_anti_alias(true)
            .set_color(Color::from_rgb(174, 153, 255));
        Self {
            surface,
            recorder,
            context,
            info,
            paint,
        }
    }
    pub fn draw(&mut self, scene: Scene, count: usize, frame: usize) {
        let canvas = self.surface.canvas();
        canvas.clear(Color::BLACK);
        scene.tiles(count, frame, |x, y| {
            canvas.draw_round_rect(Rect::from_xywh(x, y, 26., 23.), 5., 5., &self.paint);
        });
        let mut batch = self.recorder.snap().unwrap();
        let result = self
            .context
            .insert_recording(&graphite::InsertRecordingInfo::new(&mut batch));
        assert_eq!(result, graphite::InsertStatus::Success);
        assert!(self.context.submit_and_wait());
    }
    pub fn pixels(&mut self) -> Vec<u8> {
        let mut pixels = vec![0; (W * H * 4) as usize];
        assert!(self.context.read_pixels(
            &mut self.surface,
            &self.info,
            &mut pixels,
            W as usize * 4,
            (0, 0)
        ));
        pixels
    }
}
