//! A single-window application built from a view and a style sheet.
//!
//! ```no_run
//! use canto_ui::prelude::*;
//!
//! fn main() -> Result<(), String> {
//!     App::new().title("Tasks").size(1200, 800)
//!         .view("main.ui").style("main.css")
//!         .on_click("save", |ui| { ui.set_text("status", "Saved"); })
//!         .run()
//! }
//! ```
use crate::{
    application::Component,
    input::{Contacts, Gesture},
    paint::Canvas,
    ui::{
        Pointer, Ui,
        events::{Event, EventKind, EventPhase, Events, ModifiersState},
    },
    window::{self, Gpu, Scene},
};
use std::{cell::RefCell, path::PathBuf};
use winit::{
    dpi::LogicalSize,
    event::{MouseButton, MouseScrollDelta, WindowEvent},
    window::Window,
};

#[cfg(not(target_arch = "wasm32"))]
type Reload = Box<dyn FnMut(&Ui) -> Result<Option<Ui>, String>>;
type Mount = Box<dyn FnOnce(Events) -> Result<Component, String>>;
type Setup = Box<dyn FnOnce(&mut Component) -> Result<(), String>>;

#[must_use]
pub struct App {
    title: String,
    size: (u32, u32),
    prepared: Option<Mount>,
    view: Option<PathBuf>,
    style: Option<PathBuf>,
    events: Events,
    setup: Vec<Setup>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) reload: Option<Reload>,
}
impl Default for App {
    fn default() -> Self {
        Self {
            title: "Canto Canvas".into(),
            size: (1160, 740),
            prepared: None,
            view: None,
            style: None,
            events: Events::default(),
            setup: vec![],
            #[cfg(not(target_arch = "wasm32"))]
            reload: None,
        }
    }
}
impl App {
    pub fn new() -> Self {
        Self::default()
    }
    /// Use a compiled, embedded or dynamically prepared view without filesystem access.
    pub fn from_ui(ui: Ui) -> Self {
        Self {
            prepared: Some(Box::new(move |events| Ok(Component::mount(ui, events)))),
            ..Self::default()
        }
    }
    /// Track props and reconcile a generated XML view on signal changes.
    pub fn reactive<T: 'static>(
        read: impl FnMut() -> T + 'static,
        render: impl FnMut(&T, Option<&Ui>) -> Result<Ui, String> + 'static,
    ) -> Self {
        Self {
            prepared: Some(Box::new(move |events| {
                Component::reactive(read, render, events)
            })),
            ..Self::default()
        }
    }
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    /// Initial dimensions in logical pixels.
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.size = (width, height);
        self
    }
    pub fn view(mut self, path: impl Into<PathBuf>) -> Self {
        self.view = Some(path.into());
        self
    }
    pub fn style(mut self, path: impl Into<PathBuf>) -> Self {
        self.style = Some(path.into());
        self
    }
    pub fn on(
        mut self,
        id: impl Into<String>,
        phase: EventPhase,
        handler: impl FnMut(&mut Event, &mut Ui) + 'static,
    ) -> Self {
        self.events.on(id, phase, handler);
        self
    }
    pub fn on_click(
        self,
        id: impl Into<String>,
        mut handler: impl FnMut(&mut Ui) + 'static,
    ) -> Self {
        self.on(id, EventPhase::Bubble, move |e, ui| {
            if e.kind == EventKind::Click {
                handler(ui);
            }
        })
    }
    /// Install bindings and services after mount, before the first layout.
    pub fn setup(
        mut self,
        init: impl FnOnce(&mut Component) -> Result<(), String> + 'static,
    ) -> Self {
        self.setup.push(Box::new(init));
        self
    }
    /// Load and lay out the component without opening a native window.
    pub fn build(self) -> Result<Component, String> {
        if self.size.0 == 0 || self.size.1 == 0 {
            return Err("window dimensions must be positive".into());
        }
        let mut component = if let Some(mount) = self.prepared {
            if self.view.is_some() || self.style.is_some() {
                return Err("choose a prepared view or file paths".into());
            }
            mount(self.events)?
        } else {
            let view = self.view.ok_or("missing .ui view path")?;
            let style = self.style.ok_or("missing .css style path")?;
            let (xml, css, dark) = crate::compiler::live_component(&view, &style)
                .map_err(|e| format!("{} and {}: {e}", view.display(), style.display()))?;
            let mut ui = Ui::parse(&xml, &css)
                .map_err(|e| format!("{} and {}: {e}", view.display(), style.display()))?;
            if let Some(dark) = dark {
                ui.set_dark(dark)
            }
            Component::mount(ui, self.events)
        };
        for init in self.setup {
            init(&mut component)?;
        }
        component.try_sync()?;
        component
            .ui
            .try_layout(self.size.0 as f32, self.size.1 as f32)?;
        Ok(component)
    }
    pub fn run(self) -> Result<(), String> {
        self.run_recoverable(|_, _| Ok(()), |_, _| {})
    }
    /// Set up persistent resources once and paint each custom Canvas node.
    /// Initialization errors return through the same path as window failures.
    pub fn run_with_canvas(
        self,
        init: impl FnOnce(&Gpu, &mut Canvas) -> Result<(), String>,
        draw: impl FnMut(&mut Canvas, &crate::ui::Element) + 'static,
    ) -> Result<(), String> {
        self.launch(init, draw, None)
    }
    /// Re-run the same resource setup on device replacement. The component,
    /// listeners and current signal values survive the swap.
    pub fn run_recoverable(
        self,
        init: impl Fn(&Gpu, &mut Canvas) -> Result<(), String> + 'static,
        draw: impl FnMut(&mut Canvas, &crate::ui::Element) + 'static,
    ) -> Result<(), String> {
        let init: Restore = std::rc::Rc::new(init);
        let first = init.clone();
        self.launch(move |g, c| first(g, c), draw, Some(init))
    }
    fn launch(
        self,
        init: impl FnOnce(&Gpu, &mut Canvas) -> Result<(), String>,
        draw: impl FnMut(&mut Canvas, &crate::ui::Element) + 'static,
        restore: Option<Restore>,
    ) -> Result<(), String> {
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(LogicalSize::new(self.size.0, self.size.1));
        #[cfg(not(target_arch = "wasm32"))]
        let (app, reload) = {
            let mut app = self;
            let reload = RefCell::new(app.reload.take());
            (app, reload)
        };
        #[cfg(target_arch = "wasm32")]
        let app = self;
        let mounted = RefCell::new(Some((app.build()?, init, draw)));
        window::try_run_windows(vec![attrs], move |gpu, _| {
            let (component, init, draw) = mounted.take().ok_or("application already mounted")?;
            let mut canvas = Canvas::new(gpu);
            init(gpu, &mut canvas)?;
            Ok(AppScene {
                restore: restore.clone(),
                #[cfg(not(target_arch = "wasm32"))]
                reload: reload.take().map(|f| (std::time::Instant::now(), f, None)),
                component,
                canvas,
                draw: Box::new(draw),
                cursor: (0., 0.),
                last_size: None,
                followup: false,
                contacts: Contacts::default(),
                modifiers: ModifiersState::empty(),
            })
        })
    }
}
type Restore = std::rc::Rc<dyn Fn(&Gpu, &mut Canvas) -> Result<(), String>>;
type Draw = Box<dyn FnMut(&mut Canvas, &crate::ui::Element)>;
struct AppScene {
    #[cfg(not(target_arch = "wasm32"))]
    reload: Option<(std::time::Instant, Reload, Option<String>)>,
    restore: Option<Restore>,
    draw: Draw,
    component: Component,
    canvas: Canvas,
    cursor: (f32, f32),
    last_size: Option<(f32, f32)>,
    followup: bool,
    contacts: Contacts,
    modifiers: ModifiersState,
}
impl Scene for AppScene {
    #[cfg(not(target_arch = "wasm32"))]
    fn wake(&mut self, window: &Window) -> Option<std::time::Instant> {
        use std::time::{Duration, Instant};
        let (next, reload, previous_error) = self.reload.as_mut()?;
        let now = Instant::now();
        if now >= *next {
            *next = now + Duration::from_millis(300);
            self.component.sync();
            match reload(&self.component.ui) {
                Ok(candidate) => {
                    *previous_error = None;
                    if let Some(ui) = candidate {
                        self.component.replace_view(ui);
                        window.request_redraw();
                    }
                }
                Err(error) => {
                    if previous_error.as_ref() != Some(&error) {
                        eprintln!("Canto reload: {error}");
                        *previous_error = Some(error);
                    }
                }
            }
        }
        Some(*next)
    }
    fn restore_gpu(&mut self, gpu: &Gpu) -> Result<(), String> {
        let restore = self
            .restore
            .as_ref()
            .ok_or("one-shot initializer cannot restore the canvas. Use run_recoverable")?;
        let mut canvas = Canvas::new(gpu);
        restore(gpu, &mut canvas)?;
        self.canvas = canvas;
        self.contacts.cancel();
        self.component.events.cancel(&mut self.component.ui);
        self.followup = true;
        Ok(())
    }
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        self.component.sync();
        let ui = &mut self.component.ui;
        let size = (
            target.width() as f32 / scale,
            target.height() as f32 / scale,
        );
        if self.last_size.replace(size) != Some(size) {
            self.component
                .events
                .lifecycle(ui, EventKind::Resize(size.0, size.1));
        }
        self.canvas.frame(gpu, target, scale, |c, r| {
            ui.layout(r.w, r.h);
            ui.draw(c, &mut self.draw);
        });
        self.followup = self.component.events.animations(ui);
    }
    fn animating(&self) -> bool {
        self.followup || self.component.pending() || self.component.ui.animating()
    }
    #[cfg(feature = "desktop")]
    fn accessible_ui(&self) -> Option<&Ui> {
        Some(&self.component.ui)
    }
    #[cfg(feature = "desktop")]
    fn accessibility_action(&mut self, request: accesskit::ActionRequest) {
        self.component
            .events
            .accessibility_action(&mut self.component.ui, request);
    }
    fn event(&mut self, w: &Window, event: WindowEvent) {
        let ui = &mut self.component.ui;
        let events = &mut self.component.events;
        let (x, y) = self.cursor;
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.cursor = (p.x, p.y);
                events.pointer(ui, p.x, p.y, Pointer::Move);
                w.set_cursor(ui.cursor_at(p.x, p.y));
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                events.pointer(
                    ui,
                    x,
                    y,
                    if state.is_pressed() {
                        Pointer::Down
                    } else {
                        Pointer::Up
                    },
                );
            }
            WindowEvent::DroppedFile(path) => {
                events.drop_file(ui, x, y, path);
            }
            WindowEvent::CursorLeft { .. } => events.leave(ui),
            WindowEvent::MouseInput {
                button: MouseButton::Right,
                state,
                ..
            } if state.is_pressed() => {
                events.context_menu(ui, x, y);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(a, b) => (a * 32., b * 32.),
                    MouseScrollDelta::PixelDelta(p) => p.to_logical::<f32>(w.scale_factor()).into(),
                };
                events.wheel(ui, x, y, -dx, -dy);
            }
            WindowEvent::Touch(t) => match self.contacts.touch(&t, w.scale_factor()) {
                Some(Gesture::Press(x, y)) => {
                    events.pointer(ui, x, y, Pointer::Down);
                }
                Some(Gesture::Drag(x, y)) => {
                    events.pointer(ui, x, y, Pointer::Move);
                }
                Some(Gesture::Release(x, y)) => {
                    events.pointer(ui, x, y, Pointer::Up);
                }
                Some(Gesture::Cancel) => events.cancel(ui),
                _ => return,
            },
            WindowEvent::ModifiersChanged(state) => {
                self.modifiers = state.state();
                return;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                events.key(
                    ui,
                    event.logical_key,
                    self.modifiers,
                    event.state.is_pressed(),
                );
            }
            WindowEvent::Focused(false) => {
                self.contacts.cancel();
                self.modifiers = ModifiersState::empty();
                events.cancel(ui);
            }
            _ => return,
        }
        w.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        reactive::signal,
        ui::events::{Key, NamedKey},
    };
    #[test]
    fn invalid_input_fails_before_window_creation() {
        assert!(
            App::new()
                .size(0, 500)
                .run()
                .unwrap_err()
                .contains("positive")
        );
        assert!(
            App::new()
                .view("absent.ui")
                .style("absent.css")
                .build()
                .err()
                .unwrap()
                .contains("absent.ui")
        );
    }
    #[test]
    fn file_view_reacts_to_activation_without_gpu() {
        let base =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/portable");
        let count = signal(4);
        let writer = count.clone();
        let mut c = App::new()
            .size(420, 360)
            .view(base.join("view.ui"))
            .style(base.join("view.css"))
            .on_click("plus", move |_| writer.update(|n| *n += 1))
            .setup(move |c| c.bind_text("count", move || count.get()))
            .build()
            .unwrap();
        assert_eq!(c.ui.get("count").unwrap().text, "4");
        assert!(c.events.focus(&mut c.ui, "plus"));
        c.events.key(
            &mut c.ui,
            Key::Named(NamedKey::Enter),
            ModifiersState::empty(),
            true,
        );
        assert!(c.sync());
        assert_eq!(c.ui.get("count").unwrap().text, "5");
        c.ui.try_layout(420., 360.).unwrap();
        let (x, y) = c.ui.get("plus").unwrap().bounds.center();
        c.events.pointer(&mut c.ui, x, y, Pointer::Down);
        c.events.pointer(&mut c.ui, x, y, Pointer::Up);
        assert!(c.sync());
        assert_eq!(c.ui.get("count").unwrap().text, "6");
        c.events.on("", EventPhase::Capture, |e, _| {
            if matches!(e.kind, EventKind::PointerDown(..)) {
                e.prevent_default();
            }
        });
        c.events.pointer(&mut c.ui, x, y, Pointer::Down);
        c.events.pointer(&mut c.ui, x, y, Pointer::Up);
        assert!(!c.sync());
    }
}

#[test]
#[ignore = "requires GPU"]
fn resource_recreation_preserves_component_state() {
    let instance = wgpu::Instance::default();
    let first = Gpu::try_new(&instance, None).unwrap().0;
    let next = Gpu::try_new(&instance, None).unwrap().0;
    let mut app = AppScene {
        #[cfg(not(target_arch = "wasm32"))]
        reload: None,
        restore: Some(std::rc::Rc::new(|_, canvas| {
            canvas.load_image(
                "badge",
                br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"/>"#,
            )
        })),
        draw: Box::new(|_, _| {}),
        component: App::from_ui(Ui::parse("<Text id='status'>Ready</Text>", "").unwrap())
            .build()
            .unwrap(),
        canvas: Canvas::new(&first),
        cursor: (0., 0.),
        last_size: None,
        followup: false,
        contacts: Default::default(),
        modifiers: Default::default(),
    };
    app.component.ui.set_text("status", "Updated");
    app.restore_gpu(&next).unwrap();
    assert!(app.canvas.image("badge").is_some());
    assert_eq!(app.component.ui.get("status").unwrap().text, "Updated");
    app.restore = Some(std::rc::Rc::new(|_, _| Err("missing asset".into())));
    assert_eq!(app.restore_gpu(&first).unwrap_err(), "missing asset");
    assert!(app.canvas.image("badge").is_some());
}
