use i_slint_core::{
    api::{PhysicalSize, Window},
    graphics::RequestedGraphicsAPI,
    partial_renderer::DirtyRegion,
    platform::{Platform, PlatformError, Renderer, WindowAdapter},
    renderer::DrawOutcome,
};
use i_slint_renderer_skia::{SkiaRenderer, SkiaSharedContext, Surface};
use objc2::rc::Retained;
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use skia_safe::{AlphaType, ColorType, ImageInfo, gpu};
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
    sync::Arc,
    time::Instant,
};
slint::slint! {
 #[edition = "1.19"]
 export component GridBench inherits Window {
    width:1280px; height:800px; background:black;
    in property <int> count;
    in property <int> mode;
    in property <float> phase;
    Rectangle {
      x:40px; y:50px + (root.mode==1 ? root.phase * 12px : 0px);
      width:1200px; height:740px;
      for tile[i] in root.count: Rectangle{
        x: mod(i,40)*30px;
        y: floor(i / 40)*27px + (root.mode==2 ? (mod(i,2)==0 ? root.phase : 1 - root.phase)*12px : 0px);
        width:26px;height:23px;border-radius:5px;background:#ae99ff;
      }
    }
 }
}
struct Target {
    surface: skia_safe::Surface,
    context: gpu::DirectContext,
    info: ImageInfo,
}
#[derive(Clone)]
struct Offscreen(Rc<RefCell<Target>>);
impl Offscreen {
    fn create() -> Self {
        let device = MTLCreateSystemDefaultDevice().unwrap();
        eprintln!("Slint / {} / Ganesh", device.name());
        let queue = device.newCommandQueue().unwrap();
        // SAFETY: the Metal objects are valid and Skia retains its own references.
        let backend = unsafe {
            gpu::mtl::BackendContext::new(
                Retained::as_ptr(&device).cast_mut().cast(),
                Retained::as_ptr(&queue).cast_mut().cast(),
            )
        };
        let mut context = gpu::direct_contexts::make_metal(&backend, None).unwrap();
        let info = ImageInfo::new((1280, 800), ColorType::RGBA8888, AlphaType::Premul, None);
        let surface = gpu::surfaces::render_target(
            &mut context,
            gpu::Budgeted::Yes,
            &info,
            1,
            gpu::SurfaceOrigin::TopLeft,
            None,
            false,
            false,
        )
        .unwrap();
        Self(Rc::new(RefCell::new(Target {
            surface,
            context,
            info,
        })))
    }
    fn verify(&self, count: usize, kind: usize, frame: usize) {
        let Target { surface, info, .. } = &mut *self.0.borrow_mut();
        let mut pixels = vec![0; 1280 * 800 * 4];
        assert!(surface.read_pixels(info, &mut pixels, 1280 * 4, (0, 0)));
        for i in 0..count {
            let x = 40 + i % 40 * 30;
            let y = 50
                + i / 40 * 27
                + match kind {
                    0 => 0,
                    2 if i % 2 == 1 => 12 - frame / 5,
                    _ => frame / 5,
                };
            for (dx, dy) in [
                (13, 11),
                (13, 1),
                (13, 21),
                (1, 11),
                (24, 11),
                (0, 0),
                (27, 11),
                (13, 24),
            ] {
                let j = ((y + dy) * 1280 + x + dx) * 4;
                assert_eq!(
                    pixels[j..j + 4],
                    if dx == 0 || dx == 27 || dy == 24 {
                        [0, 0, 0, 255]
                    } else {
                        [174, 153, 255, 255]
                    },
                    "tile {i} {dx},{dy}"
                );
            }
        }
        let area = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[2] > 127)
            .count();
        assert!((565 * count..=590 * count).contains(&area));
    }
}
impl Surface for Offscreen {
    fn new(
        _: &SkiaSharedContext,
        _: Arc<dyn raw_window_handle::HasWindowHandle + Sync + Send>,
        _: Arc<dyn raw_window_handle::HasDisplayHandle + Sync + Send>,
        _: PhysicalSize,
        _: Option<RequestedGraphicsAPI>,
        _: bool,
    ) -> Result<Self, PlatformError> {
        Ok(Self::create())
    }
    fn name(&self) -> &'static str {
        "Metal bench"
    }
    fn bits_per_pixel(&self) -> Result<u8, PlatformError> {
        Ok(32)
    }
    fn resize_event(&self, _: PhysicalSize) -> Result<(), PlatformError> {
        Ok(())
    }
    fn render(
        &self,
        _: &Window,
        _: PhysicalSize,
        draw: &dyn Fn(
            &skia_safe::Canvas,
            Option<&mut gpu::DirectContext>,
            u8,
        ) -> Result<Option<DirtyRegion>, PlatformError>,
        _: &RefCell<Option<Box<dyn FnMut()>>>,
    ) -> Result<DrawOutcome, PlatformError> {
        let Target {
            surface, context, ..
        } = &mut *self.0.borrow_mut();
        draw(surface.canvas(), Some(context), 0)?;
        context
            .flush_and_submit_surface(surface, gpu::SyncCpu::Yes)
            .unwrap();
        Ok(DrawOutcome::Success)
    }
}
struct Adapter {
    window: Window,
    renderer: SkiaRenderer,
}
impl WindowAdapter for Adapter {
    fn window(&self) -> &Window {
        &self.window
    }
    fn renderer(&self) -> &dyn Renderer {
        &self.renderer
    }
    fn size(&self) -> PhysicalSize {
        PhysicalSize::new(1280, 800)
    }
}
struct Headless(Rc<Adapter>);
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}
fn main() {
    let target = Offscreen::create();
    let adapter = Rc::new_cyclic(|weak: &Weak<Adapter>| Adapter {
        window: Window::new(weak.clone()),
        renderer: SkiaRenderer::new_with_surface(
            &SkiaSharedContext::default(),
            Box::new(target.clone()),
        ),
    });
    slint::platform::set_platform(Box::new(Headless(adapter.clone()))).unwrap();
    let view = GridBench::new().unwrap();
    view.show().unwrap();
    for count in [100, 1000] {
        view.set_count(count);
        for (kind, label) in ["Static", "Group", "Tiles"].into_iter().enumerate() {
            view.set_mode(kind as i32);
            let mut times = Vec::with_capacity(120);
            for frame in [0usize, 60].into_iter().chain(100..240) {
                let start = Instant::now();
                view.set_phase(1. - (frame % 120).abs_diff(60) as f32 / 60.);
                assert!(matches!(
                    adapter.renderer.render().unwrap(),
                    DrawOutcome::Success
                ));
                let elapsed = start.elapsed();
                if frame <= 60 {
                    target.verify(count as usize, kind, frame)
                }
                if frame >= 120 {
                    times.push(elapsed)
                }
            }
            times.sort_unstable();
            println!(
                "{count},{label},slint,{:.3},{:.3}",
                times[59].as_secs_f64() * 1000.,
                times[113].as_secs_f64() * 1000.
            );
        }
    }
}
