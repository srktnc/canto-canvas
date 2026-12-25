use std::sync::Arc;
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

pub trait Scene {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32);
    fn event(&mut self, _window: &Window, _event: WindowEvent) {}
    fn wake(&mut self, _window: &Window) -> Option<std::time::Instant> {
        None
    }
    fn animating(&self) -> bool {
        false
    }
}

struct Display<S> {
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
    title: String,
    init: F,
    display: Option<Display<S>>,
}

impl<S: Scene, F: Fn(&Gpu) -> S> ApplicationHandler for App<S, F> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.display.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(LogicalSize::new(1160, 740))
            .with_min_inner_size(LogicalSize::new(880, 660));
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
        let scene = (self.init)(&gpu);
        let mut display = Display {
            instance,
            window,
            gpu,
            surface,
            config,
            scene,
        };
        display.resize();
        self.display = Some(display);
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let Some(d) = self.display.as_mut()
            && let Some(deadline) = d.scene.wake(&d.window)
        {
            events.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(deadline));
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(d) = self.display.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => d.resize(),
            WindowEvent::RedrawRequested => d.render(),
            WindowEvent::Occluded(false) => d.window.request_redraw(),
            other => d.scene.event(&d.window, other),
        }
    }
}

pub fn run<S: Scene>(
    title: &str,
    init: impl Fn(&Gpu) -> S,
) -> Result<(), winit::error::EventLoopError> {
    EventLoop::new()?.run_app(&mut App {
        title: title.into(),
        init,
        display: None,
    })
}
