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

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    pub fn new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> (Self, wgpu::Adapter) {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: surface,
            ..Default::default()
        }))
        .expect("no compatible GPU");
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
            .expect("GPU unavailable");
        (Self { device, queue }, adapter)
    }
}

#[cfg(feature = "desktop")]
type UserEvent = accesskit_winit::Event;
#[cfg(not(feature = "desktop"))]
type UserEvent = ();

pub trait Scene {
    fn mounted(&mut self, _window: &Window) {}
    /// Persist window state before a normal close while the window is live.
    fn closing(&mut self, _window: &Window) {}
    /// Let a custom title bar dismiss only its own window.
    fn should_close(&self) -> bool {
        false
    }
    #[cfg(feature = "desktop")]
    fn accessible_ui(&self) -> Option<&crate::ui::Ui> {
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

struct Display<S> {
    #[cfg(feature = "desktop")]
    access: Option<accesskit_winit::Adapter>,
    instance: wgpu::Instance,
    window: Arc<Window>,
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    scene: S,
}

impl<S: Scene> Display<S> {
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
    fn render(&mut self) {
        if self.config.width == 0 || self.config.height == 0 {
            return;
        }
        match self.surface.get_current_texture() {
            Frame::Success(frame) | Frame::Suboptimal(frame) => {
                self.scene
                    .render(&self.gpu, &frame.texture, self.window.scale_factor() as f32);
                self.window.pre_present_notify();
                self.gpu.queue.present(frame);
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
                    .expect("restore surface");
                self.resize()
            }
            Frame::Timeout => self.window.request_redraw(),
            Frame::Occluded => (),
            Frame::Validation => panic!("surface validation failed"),
        }
    }
}

struct App<S, F> {
    attrs: Vec<winit::window::WindowAttributes>,
    init: F,
    windows: std::collections::HashMap<WindowId, Display<S>>,
    #[cfg(feature = "desktop")]
    proxy: winit::event_loop::EventLoopProxy<UserEvent>,
}

impl<S: Scene, F: Fn(&Gpu, usize) -> S> ApplicationHandler<UserEvent> for App<S, F> {
    #[cfg(target_os = "android")]
    fn suspended(&mut self, _: &ActiveEventLoop) {
        // NativeActivity can destroy its ANativeWindow on suspension.
        self.windows.clear();
        self.attrs = vec![Window::default_attributes()];
    }
    fn resumed(&mut self, events: &ActiveEventLoop) {
        for (index, attrs) in self.attrs.drain(..).enumerate() {
            let visible = attrs.visible;
            let transparent = attrs.transparent;
            let attrs = attrs.with_visible(false);
            let window = Arc::new(events.create_window(attrs).expect("create window"));
            let instance = wgpu::Instance::default();
            let surface = instance
                .create_surface(window.clone())
                .expect("create surface");
            let (gpu, adapter) = Gpu::new(&instance, Some(&surface));
            let mut config = surface
                .get_default_config(&adapter, 1, 1)
                .expect("surface format");
            let caps = surface.get_capabilities(&adapter);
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
            let mut scene = (self.init)(&gpu, index);
            #[cfg(feature = "desktop")]
            let access = scene.accessible_ui().map(|_| {
                accesskit_winit::Adapter::with_event_loop_proxy(events, &window, self.proxy.clone())
            });
            scene.mounted(&window);
            window.set_visible(visible);
            let mut display = Display {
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
        match event {
            WindowEvent::CloseRequested => {}
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => d.resize(),
            WindowEvent::RedrawRequested => d.render(),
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
    if attrs.is_empty() {
        return Ok(());
    }
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    #[cfg(feature = "desktop")]
    let proxy = event_loop.create_proxy();
    event_loop.run_app(&mut App {
        attrs,
        init,
        windows: Default::default(),
        #[cfg(feature = "desktop")]
        proxy,
    })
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
        attrs: vec![Window::default_attributes()],
        init: move |gpu: &Gpu, _| init(gpu),
        windows: Default::default(),
    })
}

#[cfg(not(target_arch = "wasm32"))]
mod worker;
#[cfg(not(target_arch = "wasm32"))]
pub use worker::RenderWorker;
