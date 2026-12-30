use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;
use wgpu::CurrentSurfaceTexture as Frame;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

pub use canto_gpu::Gpu;

#[cfg(feature = "desktop")]
type UserEvent = accesskit_winit::Event;
#[cfg(not(feature = "desktop"))]
type UserEvent = ();

#[cfg(feature = "desktop")]
pub trait Accessible {
    fn accessibility_tree(&self, scale: f64) -> accesskit::TreeUpdate;
}

pub trait Scene {
    /// Called when queue presentation returns. This does not signal scanout.
    fn presented(&mut self) {}
    fn mounted(&mut self, _window: &Window) {}
    /// Called before Android drops native window and device resources.
    /// Store logical state in data shared with the initializer.
    fn suspended(&mut self) {}
    /// Called on the native event-loop thread before drawing on a replacement
    /// device. Rebuild all resource handles here. CPU state stays in the scene.
    fn restore_gpu(&mut self, _gpu: &Gpu) -> Result<(), String> {
        Err("device lost: this scene has no GPU resource restoration callback".into())
    }
    /// Persist window state before a normal close while the window is live.
    fn closing(&mut self, _window: &Window) {}
    /// Let a custom title bar dismiss only its own window.
    fn should_close(&self) -> bool {
        false
    }
    #[cfg(feature = "desktop")]
    fn accessible_ui(&self) -> Option<&dyn Accessible> {
        None
    }
    #[cfg(feature = "desktop")]
    fn accessibility_action(&mut self, _request: accesskit::ActionRequest) {}

    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32);
    fn event(&mut self, _window: &Window, _event: WindowEvent) {}
    fn wake(&mut self, _window: &Window) -> Option<Instant> {
        None
    }
    fn animating(&self) -> bool {
        false
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn monitor_loss(device: &wgpu::Device, window: &Arc<Window>) -> Arc<std::sync::atomic::AtomicBool> {
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let pending = flag.clone();
    let window = Arc::downgrade(window);
    device.set_device_lost_callback(move |_, _| {
        pending.store(true, std::sync::atomic::Ordering::Release);
        if let Some(w) = window.upgrade() {
            w.request_redraw()
        }
    });
    flag
}

struct Display<S> {
    #[cfg(not(target_arch = "wasm32"))]
    lost: Arc<std::sync::atomic::AtomicBool>,
    #[cfg(feature = "desktop")]
    access: Option<accesskit_winit::Adapter>,
    instance: wgpu::Instance,
    window: Arc<Window>,
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    scene: S,
}

fn configuration(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
    transparent: bool,
) -> Result<wgpu::SurfaceConfiguration, String> {
    let mut config = surface
        .get_default_config(adapter, 1, 1)
        .ok_or("no supported surface format")?;
    let caps = surface.get_capabilities(adapter);
    config.usage |= caps.usages & wgpu::TextureUsages::COPY_SRC;
    let formats = caps.formats;
    if let Some(format) = formats.into_iter().find(|f| {
        matches!(
            f,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
        )
    }) {
        config.format = format;
    }
    config.present_mode = wgpu::PresentMode::AutoVsync;
    if transparent
        && caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
    {
        config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
    }
    Ok(config)
}
impl<S: Scene> Display<S> {
    #[cfg(not(target_arch = "wasm32"))]
    fn recover(&mut self) -> Result<(), String> {
        if !self.lost.load(std::sync::atomic::Ordering::Acquire) {
            return Ok(());
        }
        let (gpu, adapter) = Gpu::try_new(&self.instance, Some(&self.surface))?;
        let config = configuration(
            &self.surface,
            &adapter,
            self.config.alpha_mode == wgpu::CompositeAlphaMode::PreMultiplied,
        )?;
        let lost = monitor_loss(&gpu.device, &self.window);
        self.scene.restore_gpu(&gpu)?;
        self.lost = lost;
        self.config = config;
        self.gpu = gpu;
        self.resize();
        Ok(())
    }
    fn resize(&mut self) {
        let size = self.window.inner_size();
        self.config.width = size.width;
        self.config.height = size.height;
        if size.width > 0 && size.height > 0 {
            self.surface.configure(&self.gpu.device, &self.config);
            // AppKit inserts native effect views above existing backing
            // sublayers. Keep Metal pixels above the backdrop on resize and
            // on surface recreation as well as on the initial frame.
            #[cfg(target_os = "macos")]
            if self.config.alpha_mode == wgpu::CompositeAlphaMode::PreMultiplied {
                // SAFETY: this runs on winit's main thread, before acquiring a
                // frame. We only set the layer stacking order under wgpu's lock.
                // No resource is retained, removed or destroyed.
                if let Some(surface) = unsafe { self.surface.as_hal::<wgpu::hal::api::Metal>() } {
                    surface.render_layer().lock().setZPosition(1.);
                }
            }
            self.window.request_redraw();
        }
    }
    fn render(&mut self) -> Result<(), String> {
        if self.config.width == 0 || self.config.height == 0 {
            return Ok(());
        }
        match self.surface.get_current_texture() {
            Frame::Success(frame) | Frame::Suboptimal(frame) => {
                self.scene
                    .render(&self.gpu, &frame.texture, self.window.scale_factor() as f32);
                self.window.pre_present_notify();
                self.gpu.queue.present(frame);
                self.scene.presented();
                #[cfg(feature = "desktop")]
                if let Some(adapter) = &mut self.access
                    && let Some(ui) = self.scene.accessible_ui()
                {
                    adapter.update_if_active(|| ui.accessibility_tree(self.window.scale_factor()));
                }
                if self.scene.animating() {
                    self.window.request_redraw();
                }
            }
            Frame::Outdated => self.resize(),
            Frame::Lost => {
                self.surface = self
                    .instance
                    .create_surface(self.window.clone())
                    .map_err(|e| format!("surface restore: {e}"))?;
                self.resize()
            }
            Frame::Timeout => self.window.request_redraw(),
            Frame::Occluded => (),
            Frame::Validation => return Err("surface validation failed".into()),
        }
        Ok(())
    }
}

struct App<S, F> {
    error: Option<String>,
    attrs: Vec<winit::window::WindowAttributes>,
    init: F,
    windows: std::collections::HashMap<WindowId, Display<S>>,
    #[cfg(feature = "desktop")]
    proxy: winit::event_loop::EventLoopProxy<UserEvent>,
}

impl<S: Scene, F: Fn(&Gpu, usize) -> Result<S, String>> App<S, F> {
    fn start(&mut self, events: &ActiveEventLoop) -> Result<(), String> {
        for (index, attrs) in self.attrs.drain(..).enumerate() {
            let visible = attrs.visible;
            let transparent = attrs.transparent;
            let attrs = attrs.with_visible(false);
            let window = Arc::new(
                events
                    .create_window(attrs)
                    .map_err(|e| format!("create window: {e}"))?,
            );
            let instance = wgpu::Instance::default();
            let surface = instance
                .create_surface(window.clone())
                .map_err(|e| format!("create surface: {e}"))?;
            let (gpu, adapter) = Gpu::try_new(&instance, Some(&surface))?;
            let config = configuration(&surface, &adapter, transparent)?;
            let mut scene = (self.init)(&gpu, index)?;
            #[cfg(feature = "desktop")]
            let access = scene.accessible_ui().map(|_| {
                accesskit_winit::Adapter::with_event_loop_proxy(events, &window, self.proxy.clone())
            });
            scene.mounted(&window);
            window.set_visible(visible);
            let mut display = Display {
                #[cfg(not(target_arch = "wasm32"))]
                lost: monitor_loss(&gpu.device, &window),
                #[cfg(feature = "desktop")]
                access,
                instance,
                window,
                gpu,
                surface,
                config,
                scene,
            };
            display.resize();
            self.windows.insert(display.window.id(), display);
        }
        Ok(())
    }
}
impl<S: Scene, F: Fn(&Gpu, usize) -> Result<S, String>> ApplicationHandler<UserEvent>
    for App<S, F>
{
    #[cfg(target_os = "android")]
    fn suspended(&mut self, _: &ActiveEventLoop) {
        // NativeActivity can destroy its ANativeWindow on suspension.
        for display in self.windows.values_mut() {
            display.scene.suspended();
        }
        self.windows.clear();
        self.attrs = vec![Window::default_attributes()];
    }
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Err(e) = self.start(events) {
            self.error = Some(e);
            events.exit();
        }
    }
    #[cfg(feature = "desktop")]
    fn user_event(&mut self, _: &ActiveEventLoop, event: UserEvent) {
        if let Some(d) = self.windows.get_mut(&event.window_id) {
            if let accesskit_winit::WindowEvent::ActionRequested(request) = event.window_event {
                d.scene.accessibility_action(request);
            }
            d.window.request_redraw();
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        use winit::event_loop::ControlFlow;
        let next = self
            .windows
            .values_mut()
            .filter_map(|d| d.scene.wake(&d.window))
            .min();
        events.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(d) = self.windows.get_mut(&id) else {
            return;
        };
        #[cfg(feature = "desktop")]
        if let Some(a) = &mut d.access {
            a.process_event(&d.window, &event);
        }
        let closing = matches!(event, WindowEvent::CloseRequested);
        #[cfg(not(target_arch = "wasm32"))]
        if !closing && let Err(e) = d.recover() {
            self.error = Some(e);
            events.exit();
            return;
        }
        match event {
            WindowEvent::CloseRequested => {}
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => d.resize(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = d.render() {
                    self.error = Some(e);
                    events.exit();
                }
            }
            WindowEvent::Occluded(false) => d.window.request_redraw(),
            other => d.scene.event(&d.window, other),
        }
        if closing || d.scene.should_close() {
            d.scene.closing(&d.window);
            self.windows.remove(&id);
            if self.windows.is_empty() {
                events.exit()
            }
        }
    }
}

pub fn run<S: Scene>(
    title: &str,
    init: impl Fn(&Gpu) -> S,
) -> Result<(), winit::error::EventLoopError> {
    run_windows(vec![attributes(title)], |gpu, _| init(gpu))
}

pub fn attributes(title: &str) -> winit::window::WindowAttributes {
    Window::default_attributes()
        .with_title(title)
        .with_inner_size(LogicalSize::new(1160, 740))
        .with_min_inner_size(LogicalSize::new(880, 660))
}

pub fn run_windows<S: Scene>(
    attrs: Vec<winit::window::WindowAttributes>,
    init: impl Fn(&Gpu, usize) -> S,
) -> Result<(), winit::error::EventLoopError> {
    run_native(attrs, |gpu, i| Ok(init(gpu, i)))?.map_err(|e| {
        eprintln!("{e}");
        winit::error::EventLoopError::ExitFailure(1)
    })
}

/// Return adapter, native surface and application initialization errors to the caller.
pub fn try_run_windows<S: Scene>(
    attrs: Vec<winit::window::WindowAttributes>,
    init: impl Fn(&Gpu, usize) -> Result<S, String>,
) -> Result<(), String> {
    run_native(attrs, init).map_err(|e| e.to_string())?
}
fn run_native<S: Scene>(
    attrs: Vec<winit::window::WindowAttributes>,
    init: impl Fn(&Gpu, usize) -> Result<S, String>,
) -> Result<Result<(), String>, winit::error::EventLoopError> {
    if attrs.is_empty() {
        return Ok(Ok(()));
    }
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let mut app = App {
        error: None,
        attrs,
        init,
        windows: Default::default(),
        #[cfg(feature = "desktop")]
        proxy: event_loop.create_proxy(),
    };
    event_loop.run_app(&mut app)?;
    Ok(app.error.map_or(Ok(()), Err))
}

#[cfg(target_arch = "wasm32")]
pub mod browser;
#[cfg(target_os = "android")]
pub fn run_android<S: Scene>(
    app: winit::platform::android::activity::AndroidApp,
    init: impl Fn(&Gpu) -> S,
) -> Result<(), winit::error::EventLoopError> {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .with_android_app(app)
        .build()?;
    event_loop.run_app(&mut App {
        error: None,
        attrs: vec![Window::default_attributes()],
        init: move |gpu: &Gpu, _| Ok(init(gpu)),
        windows: Default::default(),
    })
}

#[cfg(not(target_arch = "wasm32"))]
mod worker;
#[cfg(not(target_arch = "wasm32"))]
pub use worker::{LatestFrame, RenderWorker};

/// Optional frame deadline for Scene::wake. Input may request an earlier
/// redraw. Skip missed slots instead of accumulating catch-up frames.
pub struct FramePacer {
    next: Instant,
    period: std::time::Duration,
}
impl FramePacer {
    pub fn new(now: Instant, hz: u32) -> Option<Self> {
        if hz == 0 || hz > 1_000_000_000 {
            return None;
        }
        Some(Self {
            next: now,
            period: std::time::Duration::from_secs_f64(1. / hz as f64),
        })
    }
    pub fn deadline(&self) -> Instant {
        self.next
    }
    pub fn take_due(&mut self, now: Instant) -> bool {
        if now < self.next {
            return false;
        }
        let late = now.duration_since(self.next).as_nanos() % self.period.as_nanos();
        self.next = now + (self.period - std::time::Duration::from_nanos(late as u64));
        true
    }
}
#[test]
fn pacing_keeps_phase_through_late_frames() {
    use std::time::Duration;
    let start = Instant::now();
    let mut p = FramePacer::new(start, 100).unwrap();
    assert!(p.take_due(start));
    assert!(p.take_due(start + Duration::from_millis(42)));
    assert_eq!(p.deadline(), start + Duration::from_millis(50));
    assert!(!p.take_due(start + Duration::from_millis(49)));
}
