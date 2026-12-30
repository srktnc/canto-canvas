//! A 100,000-row atlas. Only the visible swatches are materialized.
use canto_canvas::{
    paint::*,
    snapshot,
    ui::{Action, Pointer, Ui},
    virtual_list::VirtualList,
    window::{self, Gpu, Scene},
};
use std::time::{Duration, Instant};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};

const ROWS: usize = 100_000;
const ROW: f32 = 55.;
fn text(c: &mut Canvas, r: Rect, x: f32, label: &str, ink: &str, size: f32) {
    c.text(
        Rect::new(r.x + x, r.y, 0., r.h),
        label,
        c.font(Color::hex(ink), size, 500., false),
        Align::Left,
    )
}
fn draw(
    c: &mut Canvas,
    rows: &VirtualList,
    focus: Option<usize>,
    hover: Option<usize>,
    id: &str,
    r: Rect,
) {
    let visible = rows.visible(0);
    let cols = [16., 106., r.w * 0.38, r.w * 0.56, r.w * 0.77];
    match id {
        "head" => {
            for (x, name) in cols
                .into_iter()
                .zip(["INDEX", "SWATCH", "HEX", "RGB", "LIGHTNESS"])
            {
                text(c, r, x, name, "9da1b8", 11.);
            }
        }
        "stats" => {
            text(
                c,
                r,
                0.,
                &format!(
                    "Rows {}–{}   ·   {} drawn",
                    visible.start + 1,
                    visible.end,
                    visible.len()
                ),
                "bdb1f5",
                13.,
            );
            c.text(
                r,
                "Click a row to expand   ·   Home / End to jump",
                c.font(Color::hex("979ab0"), 13., 440., false),
                Align::Right,
            );
        }
        "rows" => {
            c.vg.save();
            c.vg.intersect_scissor(r.x, r.y, r.w, r.h);
            for i in visible {
                let row = Rect::new(r.x, r.y + rows.position(i), r.w - 12., ROW);
                let expanded = focus == Some(i);
                if expanded || hover == Some(i) {
                    c.rect(
                        Rect::new(row.x, row.y, row.w, rows.size(i)),
                        6.,
                        &Paint::color(Color::hex(if expanded { "252539" } else { "1c1f2c" })),
                    );
                }
                let hue = ((i * 23 + 241) % 360) as f32 / 360.;
                let lightness = 0.55 + ((i * 13 + i / 360) % 24) as f32 / 100.;
                let ink = Color::hsl(hue, 0.84, lightness);
                let rgb = [ink.r, ink.g, ink.b].map(|x| (x * 255.).round() as u8);
                let [red, green, blue] = rgb;
                text(c, row, cols[0], &format!("{:06}", i + 1), "979ab0", 13.);
                let swatch = Rect::new(
                    r.x + cols[1],
                    row.y + 11.,
                    cols[2] - cols[1] - 40.,
                    ROW - 22.,
                );
                c.rect(swatch, 6., &Paint::color(ink));
                text(
                    c,
                    row,
                    cols[2],
                    &format!("#{red:02X}{green:02X}{blue:02X}"),
                    "edeefa",
                    15.,
                );
                text(
                    c,
                    row,
                    cols[3],
                    &format!("{red}   {green}   {blue}"),
                    "bec0d5",
                    14.,
                );
                let bar = Rect::new(r.x + cols[4], row.y + 25., r.w * 0.11, 5.);
                c.rect(bar, 2.5, &Paint::color(Color::hex("313441")));
                c.rect(
                    Rect::new(bar.x, bar.y, bar.w * lightness, bar.h),
                    2.5,
                    &Paint::color(ink),
                );
                text(
                    c,
                    row,
                    cols[4] + bar.w + 14.,
                    &format!("{:.0}%", lightness * 100.),
                    "bec0d5",
                    13.,
                );
                if expanded {
                    for shade in 0..10 {
                        let w = (r.w - 145.) / 10.;
                        let color = Color::hsl(hue, 0.84, 0.1 + shade as f32 * 0.09);
                        c.rect(
                            Rect::new(swatch.x + shade as f32 * w, row.y + ROW, w - 5., 28.),
                            4.,
                            &Paint::color(color),
                        );
                    }
                }
                c.rect(
                    Rect::new(row.x, row.y + rows.size(i) - 1., row.w, 1.),
                    0.,
                    &Paint::color(Color::hex("252735")),
                );
            }
            let (top, h) = rows.thumb(r.h, 36.);
            c.rect(
                Rect::new(r.x + r.w - 6., r.y + top, 5., h),
                2.5,
                &Paint::color(Color::hex("797993")),
            );
            c.vg.restore();
        }
        _ => (),
    }
}
struct Atlas {
    canvas: Canvas,
    ui: Ui,
    rows: VirtualList,
    last: Instant,
    view: Rect,
    cursor: (f32, f32),
    drag: Option<f32>,
    expanded: Option<usize>,
}
impl Atlas {
    fn new(gpu: &Gpu) -> Self {
        Self {
            canvas: Canvas::new(gpu),
            ui: Ui::parse(
                include_str!("view.ui"),
                &canto_canvas::shadcn::DARK.application(include_str!("style.css")),
            )
            .unwrap(),
            rows: VirtualList::new(ROWS, ROW),
            last: Instant::now(),
            view: Rect::default(),
            cursor: (-1., -1.),
            drag: None,
            expanded: None,
        }
    }
    fn hover(&self) -> Option<usize> {
        let r = self.view;
        if self.cursor.0 < r.x || self.cursor.0 >= r.x + r.w - 12. {
            return None;
        }
        self.rows.item_at(self.cursor.1 - r.y)
    }
    fn scroll(&mut self, amount: f32) {
        if !self.rows.is_moving() {
            self.last = Instant::now()
        }
        self.rows.scroll(amount);
    }
}
impl Scene for Atlas {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let now = Instant::now();
        self.rows.advance(now - self.last);
        self.last = now;
        self.ui.layout(
            target.width() as f32 / scale,
            target.height() as f32 / scale,
        );
        self.view = self.ui.get_mut("rows").unwrap().bounds;
        self.rows.set_viewport(self.view.h);
        let hover = self.hover();
        self.canvas.frame(gpu, target, scale, |c, _| {
            self.ui.draw(c, |c, el| {
                draw(c, &self.rows, self.expanded, hover, &el.id, el.bounds)
            });
        })
    }
    fn animating(&self) -> bool {
        self.ui.animating() || self.rows.is_moving()
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        let r = self.view;
        match e {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.cursor = (p.x, p.y);
                self.ui.pointer(p.x, p.y, Pointer::Move);
                if let Some(grab) = self.drag {
                    self.rows.drag_thumb(p.y - r.y - grab, r.h, 36.)
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                let (x, y) = self.cursor;
                if state == ElementState::Pressed {
                    self.ui.pointer(x, y, Pointer::Down);
                    if let Some(i) = self.hover() {
                        let old = self.expanded.take();
                        if let Some(j) = old {
                            self.rows.measure(j, ROW)
                        }
                        if old != Some(i) {
                            self.rows.measure(i, ROW + 44.);
                            self.expanded = Some(i);
                            self.rows.reveal(i);
                        }
                    } else if x >= r.x + r.w - 12.
                        && x < r.x + r.w + 4.
                        && y >= r.y
                        && y < r.y + r.h
                    {
                        let (top, size) = self.rows.thumb(r.h, 36.);
                        let pos = y - r.y;
                        let grab = if (top..=top + size).contains(&pos) {
                            pos - top
                        } else {
                            size * 0.5
                        };
                        self.rows.drag_thumb(pos - grab, r.h, 36.);
                        self.drag = Some(grab);
                    }
                } else {
                    self.drag = None;
                    if let Some(Action::Click(button)) = self.ui.pointer(x, y, Pointer::Up) {
                        let i = match button.as_str() {
                            "end" => ROWS - 1,
                            "middle" => ROWS / 2 - 1,
                            _ => 0,
                        };
                        self.rows
                            .jump_to(self.rows.offset() + self.rows.position(i) as f64);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => self.scroll(match delta {
                MouseScrollDelta::LineDelta(_, y) => -y * ROW,
                MouseScrollDelta::PixelDelta(d) => -d.to_logical::<f32>(w.scale_factor()).y,
            }),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                match event.logical_key {
                    Key::Named(NamedKey::Home) => self.rows.jump_to(0.),
                    Key::Named(NamedKey::End) => self.rows.jump_to(self.rows.max_offset()),
                    Key::Named(NamedKey::PageDown) => self.scroll(r.h),
                    Key::Named(NamedKey::PageUp) => self.scroll(-r.h),
                    Key::Named(NamedKey::ArrowDown) => self.scroll(ROW),
                    Key::Named(NamedKey::ArrowUp) => self.scroll(-ROW),
                    _ => return,
                }
            }
            WindowEvent::Focused(false) | WindowEvent::CursorLeft { .. } => {
                self.drag = None;
                self.cursor = (-1., -1.);
                self.ui.cancel();
            }
            _ => return,
        }
        w.request_redraw();
    }
}
fn bench() {
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("atlas-bench"),
        size: wgpu::Extent3d {
            width: 1280,
            height: 800,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut app = Atlas::new(&gpu);
    let mut frames = vec![];
    for i in 0..140 {
        let now = Instant::now();
        app.rows.jump_to(i as f64 * 37_000.);
        app.render(&gpu, &target, 1.);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        if i >= 20 {
            frames.push(now.elapsed());
        }
        assert!((9..=12).contains(&app.rows.visible(0).len()));
    }
    frames.sort();
    let info = adapter.get_info();
    println!(
        "{} / {:?}   1280x800, RGBA8, 1x   100,000 rows   {} visible now",
        info.name,
        info.backend,
        app.rows.visible(0).len()
    );
    println!(
        "20 warmups, 120 jumps, GPU wait included. Frame p50 {:.3} ms   p95 {:.3} ms",
        ms(frames[59]),
        ms(frames[113])
    );
}
fn ms(t: Duration) -> f64 {
    t.as_secs_f64() * 1e3
}
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--bench") => bench(),
        Some(file) => snapshot(file, 1160, 740, 1., |gpu| {
            let mut app = Atlas::new(gpu);
            app.rows.jump_to(49_999. * ROW as f64);
            app.expanded = Some(50_001);
            app.rows.measure(50_001, ROW + 44.);
            app
        })
        .unwrap(),
        None => window::run("Canto Canvas · Color Atlas", Atlas::new).unwrap(),
    }
}
