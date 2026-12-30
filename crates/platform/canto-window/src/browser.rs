//! A single browser canvas backed by WebGPU. Adapter initialization is
//! asynchronous, so it never blocks the browser event loop.
use super::*;
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue};
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys};

struct Web<S, F> {
    starting: bool,
    init: Option<F>,
    canvas: Option<web_sys::HtmlCanvasElement>,
    display: Rc<RefCell<Option<Display<S>>>>,
}
impl<S: Scene + 'static, F: FnOnce(&Gpu) -> S + 'static> ApplicationHandler for Web<S, F> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.starting {
            return;
        }
        self.starting = true;
        let canvas = self.canvas.as_ref().unwrap().clone();
        let attrs = Window::default_attributes().with_canvas(Some(canvas.clone()));
        let window = match events.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                if let Some(parent) = canvas.parent_element() {
                    parent.set_text_content(Some(&format!("Window: {err}")));
                }
                events.exit();
                return;
            }
        };
        let slot = self.display.clone();
        let init = self.init.take().unwrap();
        wasm_bindgen_futures::spawn_local(async move {
            let result = initialize(window, init).await;
            match result {
                Ok(mut display) => {
                    display.resize();
                    *slot.borrow_mut() = Some(display);
                }
                Err(msg) => {
                    if let Some(parent) = canvas.parent_element() {
                        parent.set_text_content(Some(&format!("WebGPU: {msg}")));
                    }
                }
            }
        });
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let mut slot = self.display.borrow_mut();
        if let Some(d) = slot.as_mut() {
            match event {
                WindowEvent::CloseRequested => {
                    d.scene.closing(&d.window);
                    events.exit()
                }
                WindowEvent::RedrawRequested => {
                    if let Err(err) = d.render() {
                        if let Some(parent) = self.canvas.as_ref().and_then(|c| c.parent_element())
                        {
                            parent.set_text_content(Some(&err));
                        }
                        events.exit();
                    }
                }
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => d.resize(),
                other => d.scene.event(&d.window, other),
            }
        }
    }
}
async fn initialize<S: Scene>(
    window: Arc<Window>,
    init: impl FnOnce(&Gpu) -> S,
) -> Result<Display<S>, String> {
    let instance = wgpu::Instance::default();
    let surface = instance
        .create_surface(window.clone())
        .map_err(|e| e.to_string())?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .map_err(|e| e.to_string())?;
    let (device, queue) = adapter
        .request_device(&Default::default())
        .await
        .map_err(|e| e.to_string())?;
    let gpu = Gpu { device, queue };
    let mut config = surface
        .get_default_config(&adapter, 1, 1)
        .ok_or("no canvas format")?;
    if let Some(f) = surface
        .get_capabilities(&adapter)
        .formats
        .into_iter()
        .find(|f| {
            matches!(
                f,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
            )
        })
    {
        config.format = f
    }
    let mut scene = init(&gpu);
    scene.mounted(&window);
    Ok(Display {
        instance,
        window,
        gpu,
        surface,
        config,
        scene,
    })
}
pub fn run<S: Scene + 'static>(
    id: &str,
    init: impl FnOnce(&Gpu) -> S + 'static,
) -> Result<(), JsValue> {
    let canvas = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|d| d.get_element_by_id(id))
        .ok_or_else(|| JsValue::from_str("missing canvas"))?
        .dyn_into::<web_sys::HtmlCanvasElement>()?;
    EventLoop::new()
        .map_err(|e| JsValue::from_str(&e.to_string()))?
        .spawn_app(Web {
            starting: false,
            canvas: Some(canvas),
            init: Some(init),
            display: Default::default(),
        });
    Ok(())
}
