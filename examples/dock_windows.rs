//! Native window slots share workspace state but use independent GPU resources.
use canto_canvas::widgets::{Field, Property};
use canto_canvas::{
    paint::{Canvas, Rect},
    widgets::{Dock, DockWindows, Placement, Widgets},
    window::{self, Gpu, Scene},
};
use std::{cell::RefCell, rc::Rc, time::Instant};
use winit::{event::WindowEvent, window::Window};

struct Workspace {
    windows: DockWindows,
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
        if std::mem::take(&mut self.shared.borrow_mut().dirty[self.slot]) {
            w.request_redraw()
        }
        None
    }
    fn closing(&mut self, _: &Window) {
        let mut state = self.shared.borrow_mut();
        state.open[self.slot] = false;
        let other = 1 - self.slot;
        if state.open[other] {
            state.windows.merge(self.slot, other, Dock::Right, 0.4);
            state.owner = other;
            state.dirty[other] = true;
        }
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        self.widgets.event(w, &e);
    }
    fn render(&mut self, g: &Gpu, target: &wgpu::Texture, scale: f32) {
        let mut state = self.shared.borrow_mut();
        let slot = self.slot;
        let other = 1 - slot;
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
        widgets: Widgets::default(),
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
        open: [true; 2],
        dirty: [false; 2],
        owner: 0,
        gain: 0.55,
        muted: false,
    }));
    let mut hosts = [0, 1].map(|slot| Host {
        shared: shared.clone(),
        slot,
        widgets: Widgets::default(),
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
}
