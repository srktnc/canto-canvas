//! Native window slots share workspace state but use independent GPU resources.
use canto_canvas::widgets::{Field, Property};
use canto_canvas::{
    paint::{Canvas, Rect},
    widgets::{Dock, DockDrag, DockWindows, Placement, Widgets},
    window::{self, Gpu, Scene},
};
use std::{cell::RefCell, rc::Rc, time::Instant};
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};

#[derive(Clone, Copy)]
struct Drag {
    tab: DockDrag,
    point: (f32, f32),
    released: bool,
}
#[derive(Clone, Copy)]
struct Origin {
    x: f64,
    y: f64,
    scale: f64,
}

struct Workspace {
    windows: DockWindows,
    origin: [Option<Origin>; 2],
    drag: Option<Drag>,
    open: [bool; 2],
    dirty: [bool; 2],
    owner: usize,
    gain: f32,
    muted: bool,
}
struct Host {
    shared: Rc<RefCell<Workspace>>,
    slot: usize,
    widgets: Widgets,
    canvas: Canvas,
}
impl Scene for Host {
    fn wake(&mut self, w: &Window) -> Option<Instant> {
        let mut state = self.shared.borrow_mut();
        state.origin[self.slot] = w.inner_position().ok().map(|p| Origin {
            x: f64::from(p.x),
            y: f64::from(p.y),
            scale: w.scale_factor(),
        });
        if std::mem::take(&mut state.dirty[self.slot]) {
            w.request_redraw()
        }
        None
    }
    fn closing(&mut self, _: &Window) {
        let mut state = self.shared.borrow_mut();
        state.open[self.slot] = false;
        state.drag = None;
        let other = 1 - self.slot;
        if state.open[other] {
            state.windows.merge(self.slot, other, Dock::Right, 0.4);
            state.owner = other;
            state.dirty[other] = true;
        }
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        self.widgets.event(w, &e);
        let mut state = self.shared.borrow_mut();
        let destination = 1 - state.owner;
        if !state.open[destination] {
            return;
        }
        match e {
            WindowEvent::CursorMoved { position, .. } => {
                if self.slot == state.owner
                    && let Some(tab) = self
                        .widgets
                        .dock_drag(1, self.slot, 3)
                        .filter(|tab| tab.tab() == 2)
                {
                    state.drag = Some(Drag {
                        tab,
                        point: (-1., -1.),
                        released: false,
                    });
                }
                // Some platforms keep dispatching moves to the captured source.
                // Convert physical screen coordinates using the receiving scale.
                if state.drag.is_none() {
                    return;
                }
                let size = w.inner_size();
                let point = if self.slot == destination {
                    let p = position.to_logical::<f32>(w.scale_factor());
                    (p.x, p.y)
                } else if position.x >= 0.
                    && position.y >= 0.
                    && position.x < f64::from(size.width)
                    && position.y < f64::from(size.height)
                {
                    // A local drop takes precedence over another window behind it.
                    (-1., -1.)
                } else if let [Some(src), Some(dst)] =
                    [state.origin[self.slot], state.origin[destination]]
                {
                    (
                        ((src.x + position.x - dst.x) / dst.scale) as f32,
                        ((src.y + position.y - dst.y) / dst.scale) as f32,
                    )
                } else {
                    (-1., -1.)
                };
                if let Some(drag) = state.drag.as_mut()
                    && !drag.released
                {
                    drag.point = point;
                    state.dirty[destination] = true;
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Released,
                ..
            } => {
                if let Some(drag) = state.drag.as_mut() {
                    drag.released = true;
                    state.dirty[destination] = true;
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => {
                state.drag = None;
                state.dirty[destination] = true;
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.logical_key == Key::Named(NamedKey::Escape) =>
            {
                state.drag = None;
                state.dirty[destination] = true;
            }
            _ => {}
        }
    }
    fn render(&mut self, g: &Gpu, target: &wgpu::Texture, scale: f32) {
        let mut state = self.shared.borrow_mut();
        let slot = self.slot;
        let other = 1 - slot;
        if let Some(drag) = state.drag
            && slot != state.owner
        {
            let accepted = self.widgets.receive_tab(
                1,
                slot,
                &mut state.windows,
                drag.tab,
                drag.point,
                drag.released,
            );
            if drag.released {
                if accepted {
                    state.owner = slot;
                    state.dirty[other] = true;
                }
                state.drag = None;
            }
        }
        self.canvas.frame(g, target, scale, |c, r| {
            self.widgets.draw(c, r, |p| {
                p.fill(r, 0., p.theme.dark);
                let mut gain = state.gain;
                let mut muted = state.muted;
                let can_move = state.open[other];
                let mut transfer = false;
                p.dock_window(
                    1,
                    r.inset(12.),
                    &mut state.windows,
                    slot,
                    &["Studio", "Monitor", "Output"],
                    |p, tab, b| {
                        let area = b.inset(18.);
                        let row = |y| Rect::new(area.x, area.y + y, area.w, 32.);
                        if tab == 2 {
                            p.inspector(
                                area,
                                0.,
                                &mut [
                                    Property {
                                        id: 2,
                                        label: "Output gain",
                                        field: Field::Scalar(&mut gain, 0.0..=1.0),
                                    },
                                    Property {
                                        id: 4,
                                        label: "Mute",
                                        field: Field::Toggle(&mut muted),
                                    },
                                ],
                                |_| {},
                            );
                            if can_move {
                                transfer = p.primary(3, row(96.), "Move output to other window");
                            }
                        } else {
                            p.label(row(0.), &format!("Output level   {:.0}%", gain * 100.));
                            p.progress(row(44.), if muted { 0. } else { gain });
                        }
                    },
                );
                if state.gain != gain || state.muted != muted {
                    state.muted = muted;
                    state.gain = gain;
                    state.dirty = [true; 2]
                }
                if transfer
                    && state.owner == slot
                    && state
                        .windows
                        .transfer(slot, other, 2, Some((other, Placement::After)))
                {
                    state.owner = other;
                    state.dirty = [true; 2]
                }
            })
        });
    }
}
fn main() {
    let mut windows = DockWindows::new(3);
    assert!(windows.transfer(0, 1, 1, None));
    assert!(windows.transfer(0, 0, 2, Some((0, Placement::After))));
    let shared = Rc::new(RefCell::new(Workspace {
        windows,
        origin: [None; 2],
        drag: None,
        open: [true; 2],
        dirty: [false; 2],
        owner: 0,
        gain: 0.55,
        muted: false,
    }));
    let attrs = ["Studio", "Monitor"].map(|title| {
        Window::default_attributes()
            .with_title(title)
            .with_inner_size(winit::dpi::LogicalSize::new(520, 380))
    });
    window::run_windows(attrs.to_vec(), move |gpu, slot| Host {
        slot,
        shared: shared.clone(),
        widgets: canto_canvas::design::themed_widgets(canto_canvas::shadcn::DARK),
        canvas: Canvas::new(gpu),
    })
    .unwrap()
}

#[test]
#[ignore = "requires a GPU"]
fn output_panel_moves_with_its_model() {
    use canto_canvas::{shader::viewport, ui::Pointer};
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut windows = DockWindows::new(3);
    assert!(windows.transfer(0, 1, 1, None));
    assert!(windows.transfer(0, 0, 2, Some((0, Placement::After))));
    let shared = Rc::new(RefCell::new(Workspace {
        windows,
        origin: [None; 2],
        drag: None,
        open: [true; 2],
        dirty: [false; 2],
        owner: 0,
        gain: 0.55,
        muted: false,
    }));
    let mut hosts = [0, 1].map(|slot| Host {
        shared: shared.clone(),
        slot,
        widgets: canto_canvas::design::themed_widgets(canto_canvas::shadcn::DARK),
        canvas: Canvas::new(&g),
    });
    for slot in [0, 1] {
        let host = &mut hosts[slot];
        let target = viewport(&g, &mut host.canvas, "output", 520, 380).unwrap();
        host.render(&g, &target, 1.);
        if slot == 0 {
            for phase in [Pointer::Down, Pointer::Up] {
                host.widgets.pointer(236., 110., phase);
            }
            host.render(&g, &target, 1.);
        }
        assert!(shared.borrow().muted);
        for phase in [Pointer::Down, Pointer::Up] {
            host.widgets.pointer(100., 175., phase);
        }
        host.render(&g, &target, 1.);
        assert_eq!(shared.borrow().owner, 1 - slot);
    }
    let source = &mut hosts[0];
    let target = viewport(&g, &mut source.canvas, "source", 520, 380).unwrap();
    source.render(&g, &target, 1.);
    source.widgets.pointer(350., 25., Pointer::Down);
    source.widgets.pointer(400., 25., Pointer::Move);
    let tab = source.widgets.dock_drag(1, 0, 3).unwrap();
    assert_eq!(tab.tab(), 2);
    let destination = &mut hosts[1];
    let target = viewport(&g, &mut destination.canvas, "target", 520, 380).unwrap();
    destination.render(&g, &target, 1.);
    for released in [false, true] {
        shared.borrow_mut().drag = Some(Drag {
            tab,
            point: (42., 110.),
            released,
        });
        destination.render(&g, &target, 1.);
        assert_eq!(shared.borrow().owner, usize::from(released));
    }
}
