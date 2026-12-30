//! Bridge the public UI scene callbacks to the independent window host.
pub use canto_window::{FramePacer, Gpu, attributes};
#[cfg(not(target_arch = "wasm32"))]
pub use canto_window::{LatestFrame, RenderWorker};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;
use winit::{event::WindowEvent, window::Window};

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

#[cfg(feature = "desktop")]
impl canto_window::Accessible for crate::ui::Ui {
    fn accessibility_tree(&self, scale: f64) -> accesskit::TreeUpdate {
        self.accessibility_tree(scale)
    }
}

struct Adapter<S>(S);
impl<S: Scene> canto_window::Scene for Adapter<S> {
    fn presented(&mut self) {
        self.0.presented()
    }
    fn mounted(&mut self, w: &Window) {
        self.0.mounted(w)
    }
    fn suspended(&mut self) {
        self.0.suspended()
    }
    fn restore_gpu(&mut self, g: &Gpu) -> Result<(), String> {
        self.0.restore_gpu(g)
    }
    fn closing(&mut self, w: &Window) {
        self.0.closing(w)
    }
    fn should_close(&self) -> bool {
        self.0.should_close()
    }
    #[cfg(feature = "desktop")]
    fn accessible_ui(&self) -> Option<&dyn canto_window::Accessible> {
        self.0
            .accessible_ui()
            .map(|ui| ui as &dyn canto_window::Accessible)
    }
    #[cfg(feature = "desktop")]
    fn accessibility_action(&mut self, r: accesskit::ActionRequest) {
        self.0.accessibility_action(r)
    }
    fn render(&mut self, g: &Gpu, t: &wgpu::Texture, s: f32) {
        self.0.render(g, t, s)
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        self.0.event(w, e)
    }
    fn wake(&mut self, w: &Window) -> Option<Instant> {
        self.0.wake(w)
    }
    fn animating(&self) -> bool {
        self.0.animating()
    }
}
pub fn run<S: Scene>(
    title: &str,
    init: impl Fn(&Gpu) -> S,
) -> Result<(), winit::error::EventLoopError> {
    canto_window::run(title, |g| Adapter(init(g)))
}
pub fn run_windows<S: Scene>(
    attrs: Vec<winit::window::WindowAttributes>,
    init: impl Fn(&Gpu, usize) -> S,
) -> Result<(), winit::error::EventLoopError> {
    canto_window::run_windows(attrs, |g, i| Adapter(init(g, i)))
}
pub fn try_run_windows<S: Scene>(
    attrs: Vec<winit::window::WindowAttributes>,
    init: impl Fn(&Gpu, usize) -> Result<S, String>,
) -> Result<(), String> {
    canto_window::try_run_windows(attrs, |g, i| init(g, i).map(Adapter))
}
#[cfg(target_os = "android")]
pub fn run_android<S: Scene>(
    app: winit::platform::android::activity::AndroidApp,
    init: impl Fn(&Gpu) -> S,
) -> Result<(), winit::error::EventLoopError> {
    canto_window::run_android(app, |g| Adapter(init(g)))
}
#[cfg(target_arch = "wasm32")]
pub mod browser {
    use super::*;
    pub fn run<S: Scene + 'static>(
        id: &str,
        init: impl FnOnce(&Gpu) -> S + 'static,
    ) -> Result<(), wasm_bindgen::JsValue> {
        canto_window::browser::run(id, move |g| Adapter(init(g)))
    }
}
