use super::*;
use canto_canvas::paint::Path;
const MUTED: &str = "a2a2b3";
const TEXT: &str = "f2f1f7";
const ACCENT: &str = "c5afff";
const LEFT: f32 = 211.;
const RIGHT: f32 = 244.;
const PANEL: &str = "17171e";
const LINE: &str = "303039";

fn fill(c: &mut Canvas, r: Rect, radius: f32, ink: &str) {
    c.rect(r, radius, &Paint::color(Color::hex(ink)))
}
fn label(c: &mut Canvas, x: f32, y: f32, size: f32, text: &str, ink: &str) {
    c.text(
        Rect::new(x, y - 10., 260., 20.),
        text,
        c.font(Color::hex(ink), size, 510., false),
        Align::Left,
    );
}
fn outline(c: &mut Canvas, r: Rect, ink: &str) {
    let mut p = Path::new();
    p.rect(r.x, r.y, r.w, r.h);
    let mut pen = Paint::color(Color::hex(ink));
    pen.set_line_width(1.3);
    c.vg.stroke_path(&p, &pen);
}
fn diamond(c: &mut Canvas, x: f32, y: f32) {
    let mut p = Path::new();
    p.move_to(x - 6., y);
    p.line_to(x, y - 6.);
    p.line_to(x + 6., y);
    p.line_to(x, y + 6.);
    p.close();
    c.vg.fill_path(&p, &Paint::color(Color::hex(ACCENT)));
}
impl Studio {
    fn button(&mut self, c: &mut Canvas, r: Rect, name: &str, tool: Tool) {
        let hot = inside(r, self.pointer);
        let prime = matches!(tool, Tool::Export | Tool::Apply)
            || matches!(tool,Tool::Tab(i) if self.draft.as_ref().is_some_and(|d|d.tab==i));
        fill(
            c,
            r,
            7.,
            if prime {
                if hot { "e3d7ff" } else { ACCENT }
            } else if hot {
                "3c394b"
            } else {
                "262630"
            },
        );
        c.text(
            r,
            name,
            c.font(
                Color::hex(if prime { "1d152b" } else { TEXT }),
                12.,
                580.,
                false,
            ),
            Align::Center,
        );
        self.targets.push((r, tool))
    }
    pub fn paint(&mut self, c: &mut Canvas, r: Rect) {
        self.targets.clear();
        if self.draft.is_some() {
            self.paint_source(c, r);
            return;
        }
        fill(c, r, 0., "101016");
        let w = r.w;
        let h = r.h;
        let bottom = h - 134.;
        let right = w - RIGHT;
        let area = if self.preview {
            Rect::new(0., 62., w, h - 62.)
        } else {
            Rect::new(LEFT, 62., right - LEFT, bottom - 62.)
        };
        self.viewport = area;
        c.vg.save();
        c.vg.intersect_scissor(area.x, area.y, area.w, area.h);
        let mut grid = Path::new();
        for x in (area.x as i32..(area.x + area.w) as i32).step_by(22) {
            for y in (72..(area.y + area.h) as i32).step_by(22) {
                grid.rect(x as f32, y as f32, 1.4, 1.4)
            }
        }
        c.vg.fill_path(&grid, &Paint::color(Color::hex("343443")));
        let (cx, cy) = area.center();
        let (vw, vh) = if self.compact {
            (480., 420.)
        } else {
            (WIDTH, HEIGHT)
        };
        let scale = ((area.w - 88.) / vw)
            .min((area.h - 130.) / vh)
            .min(if self.preview { 1.7 } else { 1.12 })
            * self.magnification;
        self.zoom = scale;
        let b = Rect::new(
            cx - vw * scale / 2. + self.pan.0,
            cy - vh * scale / 2. + self.pan.1,
            vw * scale,
            vh * scale,
        );
        self.board = b;
        let caption = self
            .filename
            .rsplit_once('.')
            .map_or(self.filename.as_str(), |(stem, _)| stem);
        if b.w > 205. {
            label(c, b.x, b.y - 18., 11., caption, MUTED);
        }
        label(
            c,
            b.x + b.w - 70.,
            b.y - 18.,
            11.,
            &format!("{} × {}", vw as i32, vh as i32),
            MUTED,
        );
        c.vg.save();
        c.vg.translate(b.x, b.y);
        c.vg.scale(scale, scale);
        self.view.layout(vw, vh);
        self.view.draw_at(
            c,
            Duration::from_nanos((self.time as u64 * 10_000_000).min(2_999_999_999)),
            |_, _| {},
        );
        c.vg.restore();
        if !self.preview && !self.compact {
            self.targets.push((b, Tool::Move));
            for &idx in &self.selection {
                let item = &self.project.layers[idx];
                if item.hidden {
                    continue;
                }
                let l = item.bounds(self.time);
                let selection = Rect::new(
                    b.x + l.x * scale,
                    b.y + l.y * scale,
                    l.w * scale,
                    l.h * scale,
                );
                outline(
                    c,
                    selection,
                    if idx == self.selected {
                        "f5edff"
                    } else {
                        "b292fd"
                    },
                );
                if idx != self.selected {
                    continue;
                }
                for x in [selection.x, selection.x + selection.w] {
                    for y in [selection.y, selection.y + selection.h] {
                        fill(c, Rect::new(x - 4., y - 4., 8., 8.), 1., "8060df");
                        fill(c, Rect::new(x - 3., y - 3., 6., 6.), 1., "ffffff");
                    }
                }
                self.targets.push((
                    Rect::new(
                        selection.x + selection.w - 8.,
                        selection.y + selection.h - 8.,
                        18.,
                        18.,
                    ),
                    Tool::Resize,
                ))
            }
        }
        c.vg.restore();
        if !self.preview {
            let zbar = Rect::new(cx - 69., bottom - 47., 138., 38.);
            fill(c, zbar, 10., "191922");
            self.button(
                c,
                Rect::new(zbar.x + 4., zbar.y + 4., 30., 30.),
                "−",
                Tool::Zoom(-1),
            );
            self.button(
                c,
                Rect::new(zbar.x + 38., zbar.y + 4., 62., 30.),
                &format!("{:.0}%", scale * 100.),
                Tool::Zoom(0),
            );
            self.button(
                c,
                Rect::new(zbar.x + 104., zbar.y + 4., 30., 30.),
                "+",
                Tool::Zoom(1),
            );
        }
        fill(c, Rect::new(0., 0., w, 62.), 0., PANEL);
        fill(c, Rect::new(0., 61., w, 1.), 0., LINE);
        for i in 0..5 {
            let y = i as f32 * 2.;
            let mut p = Path::new();
            p.move_to(20., 35. - y);
            p.bezier_to(31., 7. + y, 40., 54. - y, 53., 26. + y);
            let mut pen = Paint::color(Color::hex(COLORS[i.min(3)]));
            pen.set_line_width(1.8);
            c.vg.stroke_path(&p, &pen);
        }
        c.text(
            Rect::new(64., 10., 145., 41.),
            "Canto Studio",
            c.font(Color::hex(TEXT), 22., 400., true),
            Align::Left,
        );
        if !self.preview {
            for (i, (name, tool)) in [
                ("Open", Tool::Open),
                ("Undo", Tool::Undo),
                ("Redo", Tool::Redo),
            ]
            .into_iter()
            .enumerate()
            {
                self.button(
                    c,
                    Rect::new(LEFT + 14. + i as f32 * 63., 15., 57., 32.),
                    name,
                    tool,
                );
            }
        }
        if !self.preview {
            self.button(
                c,
                Rect::new(w - 389., 14., 75., 34.),
                "Source",
                Tool::Source,
            );
        }
        c.text(
            Rect::new(w * 0.5 - 70., 10., 140., 42.),
            &self.filename,
            c.font(Color::hex(TEXT), 13., 590., false),
            Align::Center,
        );
        self.button(
            c,
            Rect::new(w - 305., 14., 86., 34.),
            if self.compact { "640 px" } else { "480 px" },
            Tool::Size,
        );
        self.button(
            c,
            Rect::new(w - 210., 14., 86., 34.),
            if self.preview { "Design" } else { "Preview" },
            Tool::Preview,
        );
        self.button(
            c,
            Rect::new(w - 115., 14., 96., 34.),
            "Export",
            Tool::Export,
        );
        if self.preview {
            return;
        }
        fill(c, Rect::new(0., 62., LEFT, h - 62.), 0., PANEL);
        fill(c, Rect::new(LEFT - 1., 62., 1., h - 62.), 0., LINE);
        label(c, 18., 94., 15., "Layers", TEXT);
        label(
            c,
            171.,
            94.,
            12.,
            &format!("{:02}", self.project.layers.len()),
            MUTED,
        );
        self.button(c, Rect::new(16., 119., 86., 32.), "+ Text", Tool::Add(true));
        self.button(
            c,
            Rect::new(109., 119., 86., 32.),
            "+ Shape",
            Tool::Add(false),
        );
        let visible = ((bottom - 300.) / 36.).floor().max(1.) as usize;
        for (row, (i, l)) in self
            .project
            .layers
            .iter()
            .enumerate()
            .rev()
            .skip(self.scroll)
            .take(visible)
            .enumerate()
        {
            let y = 172. + row as f32 * 36.;
            let line = Rect::new(8., y - 2., LEFT - 17., 34.);
            self.targets.push((line, Tool::Select(i)));
            if self.selection.contains(&i) {
                fill(c, line, 7., "362d51")
            } else if inside(line, self.pointer) {
                fill(c, line, 7., "24242e")
            }
            let color = if l.hidden {
                "757585"
            } else if self.selection.contains(&i) {
                ACCENT
            } else {
                TEXT
            };
            if l.text.is_some() {
                label(c, 21., y + 15., 15., "T", color)
            } else {
                let ink = if l.color.starts_with('#') {
                    &l.color
                } else {
                    "ffbd76"
                };
                fill(
                    c,
                    Rect::new(20., y + 9., 13., 13.),
                    if l.radius > 10. { 7. } else { 2. },
                    ink,
                );
            }
            label(
                c,
                46.,
                y + 15.,
                13.,
                &l.name.chars().take(15).collect::<String>(),
                color,
            );
            let eye = Rect::new(161., y, 33., 31.);
            self.targets.push((eye, Tool::Eye(i)));
            let mut path = Path::new();
            path.move_to(170., y + 15.);
            path.bezier_to(174., y + 8., 182., y + 8., 186., y + 15.);
            path.bezier_to(182., y + 22., 174., y + 22., 170., y + 15.);
            if l.hidden {
                path.move_to(170., y + 22.);
                path.line_to(186., y + 8.)
            }
            c.vg.stroke_path(&path, &Paint::color(Color::hex(MUTED)));
            c.dot(178., y + 15., 2., Color::hex(MUTED));
        }
        self.button(
            c,
            Rect::new(16., bottom - 111., 86., 29.),
            "Forward",
            Tool::Reorder(true),
        );
        self.button(
            c,
            Rect::new(109., bottom - 111., 86., 29.),
            "Backward",
            Tool::Reorder(false),
        );
        self.button(
            c,
            Rect::new(16., bottom - 73., 179., 33.),
            "Import PNG / SVG",
            Tool::Import,
        );
        let x = right + 20.;
        fill(c, Rect::new(right, 62., RIGHT, h - 62.), 0., PANEL);
        fill(c, Rect::new(right, 62., 1., h - 62.), 0., LINE);
        label(c, x, 94., 15., "Design", TEXT);
        let layer = self.project.layers[self.selected].clone();
        let l = layer.bounds(self.time);
        let multi = self.selection.len() > 1;
        label(
            c,
            x,
            134.,
            18.,
            &if multi {
                format!("{} layers selected", self.selection.len())
            } else {
                layer.name.chars().take(19).collect()
            },
            TEXT,
        );
        for (j, action) in [
            Arrange::Left,
            Arrange::CenterX,
            Arrange::Right,
            Arrange::Top,
            Arrange::CenterY,
            Arrange::Bottom,
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::new(x + j as f32 * 34.5, 158., 30., 29.);
            self.targets.push((r, Tool::Arrange(action)));
            fill(
                c,
                r,
                6.,
                if inside(r, self.pointer) {
                    "45395a"
                } else {
                    "272732"
                },
            );
            let horizontal = j < 3;
            let draw = |c: &mut Canvas, a: f32, b: f32, w: f32, h: f32, ink: &str| {
                let area = if horizontal {
                    Rect::new(r.x + a, r.y + b, w, h)
                } else {
                    Rect::new(r.x + b, r.y + a, h, w)
                };
                fill(c, area, 0.6, ink)
            };
            let k = (j % 3) as f32;
            draw(c, 7. + k * 7., 6., 1.5, 17., ACCENT);
            draw(c, 8. - k * 0.5, 9., 14., 4., TEXT);
            draw(c, 8. + k * 2., 16., 9., 4., TEXT);
        }
        label(
            c,
            x,
            212.,
            12.,
            if multi { "Primary layer" } else { "Geometry" },
            MUTED,
        );
        let dynamic = if layer.text.is_some() {
            ("Size", layer.size)
        } else {
            ("R", layer.radius)
        };
        for (i, (key, value)) in [
            ("X", l.x),
            ("Y", l.y),
            ("W", l.w),
            ("H", l.h),
            dynamic,
            ("%", layer.opacity * 100.),
        ]
        .into_iter()
        .enumerate()
        {
            let a = Rect::new(
                x + (i % 2) as f32 * 106.,
                229. + (i / 2) as f32 * 41.,
                98.,
                34.,
            );
            self.targets.push((a, Tool::Field(i)));
            fill(
                c,
                a,
                6.,
                if inside(a, self.pointer) {
                    "353443"
                } else {
                    "24242e"
                },
            );
            label(c, a.x + 11., a.y + 17., 12., key, MUTED);
            label(c, a.x + 49., a.y + 17., 13., &format!("{value:.0}"), TEXT);
        }
        label(
            c,
            x,
            370.,
            13.,
            if layer.asset.is_some() {
                "Image"
            } else {
                "Fill"
            },
            TEXT,
        );
        if layer.asset.is_none() {
            for (i, color) in COLORS.iter().enumerate() {
                let a = Rect::new(x + i as f32 * 35., 389., 28., 28.);
                fill(c, a, 7., color);
                if &layer.color == color || inside(a, self.pointer) {
                    outline(c, a.inset(-2.), ACCENT)
                }
                self.targets.push((a, Tool::Color(i)));
            }
        }
        if multi {
            label(c, x, 445., 12., "Stack selected layers", MUTED);
            self.button(
                c,
                Rect::new(x, 460., 56., 31.),
                "Row",
                Tool::Arrange(Arrange::Row),
            );
            self.button(
                c,
                Rect::new(x + 61., 460., 67., 31.),
                "Column",
                Tool::Arrange(Arrange::Column),
            );
            self.button(
                c,
                Rect::new(x + 133., 460., 71., 31.),
                &format!("Gap {:.0}", self.gap),
                Tool::Gap,
            );
        } else if layer.text.is_some() {
            let a = Rect::new(x, 436., 204., 44.);
            fill(c, a, 6., "24242e");
            self.editor.draw(c, a)
        } else {
            label(
                c,
                x,
                445.,
                12.,
                if layer.asset.is_some() {
                    "Cover"
                } else if layer.color.starts_with('#') {
                    &layer.color
                } else {
                    "Linear gradient"
                },
                MUTED,
            );
        }
        self.button(
            c,
            Rect::new(x, 515., 99., 34.),
            "Duplicate",
            Tool::Duplicate,
        );
        self.button(
            c,
            Rect::new(x + 106., 515., 98., 34.),
            "Delete",
            Tool::Delete,
        );
        fill(c, Rect::new(0., bottom, w, 134.), 0., "191922");
        fill(c, Rect::new(0., bottom, w, 1.), 0., LINE);
        self.button(
            c,
            Rect::new(17., bottom + 12., 35., 30.),
            "‹",
            Tool::Step(false),
        );
        self.button(
            c,
            Rect::new(123., bottom + 12., 35., 30.),
            "›",
            Tool::Step(true),
        );
        self.button(
            c,
            Rect::new(163., bottom + 12., 34., 30.),
            &format!("{}×", self.rate),
            Tool::Rate,
        );
        self.button(
            c,
            Rect::new(57., bottom + 12., 61., 30.),
            if self.playing.is_some() {
                "Pause"
            } else {
                "Play"
            },
            Tool::Play,
        );
        label(
            c,
            18.,
            bottom + 58.,
            13.,
            &format!("{:.2} / 3.00 s", self.time as f32 / 100.),
            ACCENT,
        );
        self.button(
            c,
            Rect::new(17., bottom + 76., 180., 28.),
            if layer.keys.contains_key(&self.time) {
                "Remove keyframe"
            } else {
                "+ Keyframe"
            },
            Tool::Keyframe,
        );
        self.timeline = Rect::new(LEFT + 24., bottom + 14., w - LEFT - 69., 90.);
        let t = self.timeline;
        self.targets.push((t, Tool::Seek));
        fill(c, Rect::new(t.x, bottom + 64., t.w, 28.), 6., "302a45");
        for i in 0..=30 {
            let x = t.x + t.w * i as f32 / 30.;
            let length = if i % 5 == 0 {
                label(
                    c,
                    x - 7.,
                    bottom + 25.,
                    11.,
                    &format!("{:.1}", i as f32 / 10.),
                    MUTED,
                );
                14.
            } else {
                6.
            };
            fill(
                c,
                Rect::new(x, bottom + 55. - length, 1., length),
                0.,
                "666576",
            );
        }
        for k in layer.keys.keys() {
            let x = t.x + t.w * (*k as f32 / END as f32);
            let hit = Rect::new(x - 10., bottom + 64., 20., 28.);
            if inside(hit, self.pointer) {
                c.dot(x, bottom + 78., 10., Color::hex("54486c"));
            }
            diamond(c, x, bottom + 78.);
            self.targets.push((hit, Tool::KeyAt(*k)));
        }
        let tick = t.x + t.w * self.time as f32 / END as f32;
        fill(c, Rect::new(tick - 1., bottom + 37., 2., 66.), 1., "ff916c");
        c.dot(tick, bottom + 37., 4., Color::hex("ff916c"));
        label(
            c,
            17.,
            h - 16.,
            11.,
            &self.message.chars().take(90).collect::<String>(),
            MUTED,
        );
        label(
            c,
            w - 272.,
            h - 16.,
            11.,
            "K   Keyframe      Space   Play      P   Preview",
            MUTED,
        );
    }
}

impl Studio {
    fn paint_source(&mut self, c: &mut Canvas, r: Rect) {
        let split = (r.w * 0.49).round();
        fill(c, r, 0., "111118");
        fill(c, Rect::new(0., 0., r.w, 62.), 0., PANEL);
        fill(c, Rect::new(0., 61., r.w, 1.), 0., LINE);
        c.text(
            Rect::new(22., 10., 165., 42.),
            "Canto Studio",
            c.font(Color::hex(TEXT), 22., 400., true),
            Align::Left,
        );
        label(c, 176., 31., 13., "/    Source", MUTED);
        self.button(
            c,
            Rect::new(r.w - 223., 14., 88., 34.),
            "Cancel",
            Tool::Cancel,
        );
        let valid = self.draft.as_ref().unwrap().error.is_none();
        let apply = Rect::new(r.w - 125., 14., 104., 34.);
        if valid {
            self.button(c, apply, "Apply", Tool::Apply);
        } else {
            fill(c, apply, 7., "262630");
            label(c, apply.x + 34., 31., 12., "Apply", "747485");
        }
        self.button(c, Rect::new(20., 84., 102., 33.), "view.ui", Tool::Tab(0));
        self.button(
            c,
            Rect::new(130., 84., 102., 33.),
            "style.css",
            Tool::Tab(1),
        );
        label(c, split + 32., 100., 14., "Live preview", TEXT);
        self.button(
            c,
            Rect::new(r.w - 196., 84., 82., 33.),
            if self.compact { "640 px" } else { "480 px" },
            Tool::Size,
        );
        self.button(
            c,
            Rect::new(r.w - 106., 84., 86., 33.),
            if self.playing.is_some() {
                "Pause"
            } else {
                "Play"
            },
            Tool::Play,
        );
        let draft = self.draft.as_mut().unwrap();
        let editor = &mut draft.editors[draft.tab];
        editor.draw(c, Rect::new(20., 133., split - 40., r.h - 201.));
        let status = draft
            .error
            .as_deref()
            .unwrap_or("View and styles are valid");
        let ink = if valid { "75dbb4" } else { "ff9e83" };
        c.dot(26., r.h - 35., 4., Color::hex(ink));
        label(
            c,
            40.,
            r.h - 35.,
            12.,
            &status.chars().take(82).collect::<String>(),
            ink,
        );
        let area = Rect::new(split, 133., r.w - split - 20., r.h - 201.);
        fill(c, area, 10., "0c0c14");
        let (cx, cy) = area.center();
        let width = if self.compact { 480. } else { WIDTH };
        let z = ((area.w - 56.) / width).min((area.h - 90.) / HEIGHT);
        let left = cx - width * z / 2.;
        let top = cy - HEIGHT * z / 2.;
        label(
            c,
            left,
            top - 22.,
            12.,
            &format!(
                "{} × {}    ·    {:.2} s",
                width,
                HEIGHT,
                self.time as f32 / 100.
            ),
            MUTED,
        );
        c.vg.save();
        c.vg.translate(left, top);
        c.vg.scale(z, z);
        draft.preview.layout(width, HEIGHT);
        draft.preview.draw_at(
            c,
            Duration::from_nanos((self.time as u64 * 10_000_000).min(2_999_999_999)),
            |_, _| {},
        );
        c.vg.restore();
        label(
            c,
            left,
            top + HEIGHT * z + 25.,
            12.,
            if valid {
                "Apply to edit the result on the canvas"
            } else {
                "Showing the last valid edit"
            },
            MUTED,
        );
        label(
            c,
            r.w - 314.,
            r.h - 35.,
            11.,
            "Ctrl / Cmd + Enter    Apply       Esc    Cancel",
            MUTED,
        );
    }
}
