use super::*;
use canto_canvas::paint::Path;
use canto_canvas::shadcn::DARK;
const MUTED: &str = DARK.muted;
const TEXT: &str = DARK.foreground;
const ACCENT: &str = DARK.primary;
const LEFT: f32 = 211.;
const RIGHT: f32 = 244.;
const PANEL: &str = DARK.card;
const LINE: &str = DARK.border;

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
            || matches!(tool,Tool::Inspector(i) if self.inspector==i)
            || matches!(tool,Tool::Library if self.library)
            || matches!(tool,Tool::Weight(w) if self.project.layers[self.selected].weight==w)
            || matches!(tool,Tool::Font(serif) if self.project.layers[self.selected].serif.unwrap_or(self.project.layers[self.selected].size>32.)==serif)
            || matches!(tool,Tool::Bind(kind) if self.kind==kind)
            || matches!(tool,Tool::Board(i) if self.board_index==i)
            || matches!(tool,Tool::Stack(column) if self.selected_group().and_then(|id|self.project.stacks.get(&id)).is_some_and(|s| s.column==column))
            || matches!(tool,Tool::Tab(i) if self.draft.as_ref().is_some_and(|d|d.tab==i));
        fill(
            c,
            r,
            7.,
            if prime {
                if hot { DARK.ring } else { ACCENT }
            } else if hot {
                DARK.hover
            } else {
                DARK.secondary
            },
        );
        c.text(
            r,
            name,
            c.font(
                Color::hex(if prime { DARK.on_primary } else { TEXT }),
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
        fill(c, r, 0., DARK.background);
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
        c.vg.fill_path(&grid, &Paint::color(Color::hex(DARK.border)));
        let (cx, cy) = area.center();
        let (vw, vh) = self.board_size();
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
        if !self.preview && self.board_index == 0 {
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
                        DARK.ring
                    } else {
                        DARK.primary
                    },
                );
                if idx != self.selected {
                    continue;
                }
                for x in [selection.x, selection.x + selection.w] {
                    for y in [selection.y, selection.y + selection.h] {
                        fill(c, Rect::new(x - 4., y - 4., 8., 8.), 1., DARK.primary);
                        fill(c, Rect::new(x - 3., y - 3., 6., 6.), 1., DARK.foreground);
                    }
                }
                if self.inspector == 1
                    && let Some(points) = style::polygon(item)
                {
                    for (i, [u, v]) in points.iter().enumerate() {
                        let x = selection.x + selection.w * u / 100.;
                        let y = selection.y + selection.h * v / 100.;
                        c.dot(x, y, 6., Color::hex(DARK.on_primary));
                        c.dot(
                            x,
                            y,
                            4.,
                            Color::hex(if i == self.node {
                                DARK.danger
                            } else {
                                DARK.primary
                            }),
                        );
                        self.targets
                            .push((Rect::new(x - 8., y - 8., 16., 16.), Tool::Node(i)));
                    }
                    continue;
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
        if let Some((ghost, _)) = self.drop_preview() {
            fill(c, ghost, 6., &format!("{}33", DARK.success));
            outline(c, ghost, DARK.success);
        }
        if let Some(rect) = self.marquee() {
            fill(c, rect, 1., &format!("{}30", DARK.ring));
            outline(c, rect, ACCENT);
        }
        if self.dragged && self.drag.is_some_and(|d| matches!(d.tool, Tool::Move)) {
            if let Some(g) = self.guides[0] {
                fill(
                    c,
                    Rect::new(b.x + g * scale, area.y, 1., area.h),
                    0.,
                    DARK.success,
                );
            }
            if let Some(g) = self.guides[1] {
                fill(
                    c,
                    Rect::new(area.x, b.y + g * scale, area.w, 1.),
                    0.,
                    DARK.success,
                );
            }
        }
        c.vg.restore();
        if !self.preview {
            self.button(
                c,
                Rect::new(cx + 77., bottom - 43., 77., 30.),
                if self.snap { "Snap on" } else { "Snap off" },
                Tool::Snap,
            );
            let zbar = Rect::new(cx - 69., bottom - 47., 138., 38.);
            fill(c, zbar, 10., DARK.card);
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
            &format!(
                "{} px",
                self.project.boards[(self.board_index + 1) % self.project.boards.len()][0]
            ),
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
        label(
            c,
            18.,
            94.,
            14.,
            &format!("Layers  {}", self.project.layers.len()),
            TEXT,
        );
        self.button(
            c,
            Rect::new(109., 79., 86., 30.),
            if self.library {
                "← Layers"
            } else {
                "Library"
            },
            Tool::Library,
        );
        let visible = ((bottom - 325.) / 36.).floor().max(1.) as usize;
        if self.library {
            self.paint_library(c, visible);
        } else {
            self.button(c, Rect::new(16., 119., 86., 32.), "+ Text", Tool::Add(true));
            self.button(
                c,
                Rect::new(109., 119., 86., 32.),
                "+ Shape",
                Tool::Add(false),
            );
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
                    fill(c, line, 7., DARK.hover)
                } else if inside(line, self.pointer) {
                    fill(c, line, 7., DARK.secondary);
                    if self.drag.is_some_and(|d| matches!(d.tool, Tool::Select(_))) {
                        outline(c, line, ACCENT);
                    }
                }
                let color = if l.hidden {
                    DARK.muted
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
                        DARK.danger
                    };
                    fill(
                        c,
                        Rect::new(20., y + 9., 13., 13.),
                        if l.radius > 10. { 7. } else { 2. },
                        ink,
                    );
                }
                let mut tx = 46.;
                if let Some(&group) = l.groups.last() {
                    let chip = Rect::new(41., y + 4., 38., 23.);
                    fill(c, chip, 5., DARK.hover);
                    label(c, 46., y + 15., 10., &format!("G{group}"), ACCENT);
                    self.targets.push((chip, Tool::PickGroup(group)));
                    tx = 85.;
                }
                label(
                    c,
                    tx,
                    y + 15.,
                    13.,
                    &l.name
                        .chars()
                        .take(if tx > 46. { 9 } else { 15 })
                        .collect::<String>(),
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
        }
        self.button(
            c,
            Rect::new(16., bottom - 149., 86., 29.),
            "Group",
            Tool::Group,
        );
        self.button(
            c,
            Rect::new(109., bottom - 149., 86., 29.),
            "Ungroup",
            Tool::Ungroup,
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
        for (i, name) in ["Design", "Style", "Boards", "Rust"]
            .into_iter()
            .enumerate()
        {
            self.button(
                c,
                Rect::new(x - 4. + i as f32 * 54., 79., 51., 30.),
                name,
                Tool::Inspector(i),
            );
        }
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
            } else if let Some(link) = layer.link {
                format!(
                    "#{} · {}",
                    link,
                    layer.name.chars().take(12).collect::<String>()
                )
            } else {
                layer.name.chars().take(19).collect()
            },
            TEXT,
        );
        if self.inspector == 3 {
            self.paint_binding(c, x, &layer);
        } else if self.inspector == 2 {
            self.paint_boards(c, x);
        } else if self.inspector == 1 {
            self.paint_style(c, x, &layer);
        } else {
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
                        DARK.hover
                    } else {
                        DARK.secondary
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
                        DARK.border
                    } else {
                        DARK.secondary
                    },
                );
                label(c, a.x + 11., a.y + 17., 12., key, MUTED);
                let number = if i < 4 && !layer.pixels[i] {
                    let basis = self.project.boards[0][i % 2] as f32;
                    format!("{:.1}", 100. * value / basis)
                } else {
                    format!("{value:.0}")
                };
                label(
                    c,
                    a.x + if i == 4 { 44. } else { 30. },
                    a.y + 17.,
                    13.,
                    &number,
                    TEXT,
                );
                if i < 4 {
                    let unit = Rect::new(a.x + 70., a.y + 4., 25., 26.);
                    fill(c, unit, 4., DARK.border);
                    label(
                        c,
                        unit.x + 6.,
                        a.y + 17.,
                        11.,
                        if layer.pixels[i] { "px" } else { "%" },
                        ACCENT,
                    );
                    self.targets.push((unit, Tool::Unit(i)));
                }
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
                let live = self.selected_group().is_some();
                label(
                    c,
                    x,
                    445.,
                    12.,
                    if live {
                        "Auto layout  ·  click again to free"
                    } else {
                        "Stack selected layers"
                    },
                    MUTED,
                );
                self.button(
                    c,
                    Rect::new(x, 460., 56., 31.),
                    "Row",
                    if live {
                        Tool::Stack(false)
                    } else {
                        Tool::Arrange(Arrange::Row)
                    },
                );
                self.button(
                    c,
                    Rect::new(x + 61., 460., 67., 31.),
                    "Column",
                    if live {
                        Tool::Stack(true)
                    } else {
                        Tool::Arrange(Arrange::Column)
                    },
                );
                self.button(
                    c,
                    Rect::new(x + 133., 460., 71., 31.),
                    &format!("Gap {:.0}", self.gap),
                    Tool::Gap,
                );
            } else if layer.text.is_some() {
                let a = Rect::new(x, 436., 204., 44.);
                fill(c, a, 6., DARK.secondary);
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
        }
        if self.inspector <= 1 {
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
        }
        fill(c, Rect::new(0., bottom, w, 134.), 0., DARK.card);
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
        self.paint_curve(c, right + 16., bottom + 14., &layer);
        self.timeline = Rect::new(LEFT + 24., bottom + 14., right - LEFT - 53., 90.);
        let t = self.timeline;
        self.targets.push((t, Tool::Seek));
        fill(
            c,
            Rect::new(t.x, bottom + 64., t.w, 28.),
            6.,
            DARK.secondary,
        );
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
                DARK.muted,
            );
        }
        for k in layer.keys.keys() {
            let x = t.x + t.w * (*k as f32 / END as f32);
            let hit = Rect::new(x - 10., bottom + 64., 20., 28.);
            if inside(hit, self.pointer) {
                c.dot(x, bottom + 78., 10., Color::hex(DARK.hover));
            }
            diamond(c, x, bottom + 78.);
            self.targets.push((hit, Tool::KeyAt(*k)));
        }
        let tick = t.x + t.w * self.time as f32 / END as f32;
        fill(
            c,
            Rect::new(tick - 1., bottom + 37., 2., 66.),
            1.,
            DARK.danger,
        );
        c.dot(tick, bottom + 37., 4., Color::hex(DARK.danger));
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
        fill(c, r, 0., DARK.background);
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
            fill(c, apply, 7., DARK.secondary);
            label(c, apply.x + 34., 31., 12., "Apply", DARK.muted);
        }
        self.button(c, Rect::new(20., 84., 102., 33.), "view.ui", Tool::Tab(0));
        self.button(
            c,
            Rect::new(130., 84., 102., 33.),
            "style.css",
            Tool::Tab(1),
        );
        label(c, split + 32., 100., 14., "Live preview", TEXT);
        let boards = &self.draft.as_ref().unwrap().boards;
        let [width, height] = boards[self.board_index % boards.len()].map(f32::from);
        self.button(
            c,
            Rect::new(r.w - 196., 84., 82., 33.),
            &format!("{} px", boards[(self.board_index + 1) % boards.len()][0]),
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
            .or(draft.review.as_deref())
            .unwrap_or("View and styles are valid");
        let ink = if valid { DARK.success } else { DARK.danger };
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
        fill(c, area, 10., DARK.background);
        let (cx, cy) = area.center();
        let z = ((area.w - 56.) / width).min((area.h - 90.) / height);
        let left = cx - width * z / 2.;
        let top = cy - height * z / 2.;
        self.board = Rect::new(left, top, width * z, height * z);
        self.zoom = z;
        self.viewport = area;
        label(
            c,
            left,
            top - 22.,
            12.,
            &format!(
                "{} × {}    ·    {:.2} s",
                width,
                height,
                self.time as f32 / 100.
            ),
            MUTED,
        );
        c.vg.save();
        c.vg.translate(left, top);
        c.vg.scale(z, z);
        draft.preview.layout(width, height);
        draft.preview.draw_at(
            c,
            Duration::from_nanos((self.time as u64 * 10_000_000).min(2_999_999_999)),
            |_, _| {},
        );
        c.vg.restore();
        label(
            c,
            left,
            top + height * z + 25.,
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

#[derive(Debug, PartialEq)]
enum Entry {
    Group(u32, usize),
    Layer(usize, usize),
    Asset(usize),
}
impl Studio {
    fn library_entries(&self) -> Vec<Entry> {
        let mut rows = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut by_parent = std::collections::BTreeMap::<Option<u32>, Vec<Entry>>::new();
        for (i, l) in self.project.layers.iter().enumerate().rev() {
            let mut parent = None;
            for (depth, &id) in l.groups.iter().enumerate() {
                if seen.insert(id) {
                    by_parent
                        .entry(parent)
                        .or_default()
                        .push(Entry::Group(id, depth));
                }
                parent = Some(id);
            }
            by_parent
                .entry(parent)
                .or_default()
                .push(Entry::Layer(i, l.groups.len()));
        }
        let mut stack = by_parent.remove(&None).unwrap_or_default();
        stack.reverse();
        while let Some(entry) = stack.pop() {
            if let Entry::Group(id, _) = entry
                && !self.collapsed.contains(&id)
                && let Some(children) = by_parent.remove(&Some(id))
            {
                stack.extend(children.into_iter().rev());
            }
            rows.push(entry);
        }
        rows.extend((0..self.assets.len()).map(Entry::Asset));
        rows
    }
    pub fn list_len(&self) -> usize {
        if self.library {
            self.library_entries().len()
        } else {
            self.project.layers.len()
        }
    }
    fn paint_library(&mut self, c: &mut Canvas, visible: usize) {
        label(c, 18., 136., 12., "Hierarchy  /  Assets", MUTED);
        let entries = self.library_entries();
        self.scroll = self.scroll.min(entries.len().saturating_sub(visible));
        for (row, entry) in entries
            .into_iter()
            .skip(self.scroll)
            .take(visible)
            .enumerate()
        {
            let y = 172. + row as f32 * 36.;
            let action = match entry {
                Entry::Group(id, depth) => {
                    let x = 10. + depth as f32 * 7.;
                    self.button(
                        c,
                        Rect::new(x, y, 24., 30.),
                        if self.collapsed.contains(&id) {
                            "+"
                        } else {
                            "−"
                        },
                        Tool::FoldGroup(id),
                    );
                    self.button(
                        c,
                        Rect::new(x + 28., y, 121. - x, 30.),
                        &format!("G{id} · {}", self.members(id).len()),
                        Tool::PickGroup(id),
                    );
                    Tool::InsertGroup(id)
                }
                Entry::Layer(index, depth) => {
                    let layer = &self.project.layers[index];
                    let x = 18. + depth as f32 * 7.;
                    let r = Rect::new(10., y, 184., 30.);
                    if self.selection.contains(&index) {
                        fill(c, r, 6., DARK.hover)
                    } else if inside(r, self.pointer) {
                        fill(c, r, 6., DARK.secondary)
                    }
                    let name = layer.name.chars().take(20 - depth).collect::<String>();
                    label(
                        c,
                        x,
                        y + 15.,
                        12.,
                        &name,
                        if layer.hidden { MUTED } else { TEXT },
                    );
                    self.targets.push((r, Tool::Select(index)));
                    continue;
                }
                Entry::Asset(asset) => {
                    if let Some(image) = c.image(&format!("asset{asset}")) {
                        c.rect(
                            Rect::new(18., y, 30., 30.),
                            4.,
                            &Paint::image(image, 18., y, 30., 30., 0., 1.),
                        );
                    }
                    label(c, 58., y + 15., 13., &format!("asset{asset}"), TEXT);
                    Tool::InsertAsset(asset)
                }
            };
            self.button(c, Rect::new(154., y, 40., 30.), "+", action);
        }
    }
    fn paint_curve(&mut self, c: &mut Canvas, x: f32, y: f32, layer: &Layer) {
        if layer.keys.is_empty() {
            label(c, x, y + 22., 13., "Position easing", TEXT);
            label(c, x, y + 49., 12., "Add a key to edit the curve", MUTED);
            return;
        }
        let r = Rect::new(x + 8., y + 7., 108., 74.);
        self.curve = r;
        fill(c, r.inset(-7.), 8., DARK.secondary);
        let local = layer.segments.get(&self.time).copied();
        let [a, b, u, v] = local.or(layer.easing).unwrap_or(LINEAR);
        let (x1, y1) = (r.x + r.w * a, r.y + r.h * (1. - b));
        let (x2, y2) = (r.x + r.w * u, r.y + r.h * (1. - v));
        let mut path = Path::new();
        path.move_to(r.x, r.y + r.h);
        path.line_to(x1, y1);
        path.move_to(r.x + r.w, r.y);
        path.line_to(x2, y2);
        c.vg.stroke_path(&path, &Paint::color(Color::hex(MUTED)));
        let mut path = Path::new();
        path.move_to(r.x, r.y + r.h);
        path.bezier_to(x1, y1, x2, y2, r.x + r.w, r.y);
        let mut pen = Paint::color(Color::hex(ACCENT));
        pen.set_line_width(2.);
        c.vg.stroke_path(&path, &pen);
        for (i, u, v) in [(0, x1, y1), (2, x2, y2)] {
            c.dot(
                u,
                v,
                5.,
                Color::hex(if i == 0 { DARK.danger } else { DARK.success }),
            );
            self.targets
                .push((Rect::new(u - 10., v - 10., 20., 20.), Tool::Curve(i)));
        }
        if self.time < END && layer.keys.contains_key(&self.time) {
            self.targets
                .push((Rect::new(x + 134., y, 78., 21.), Tool::Segment));
        }
        label(
            c,
            x + 136.,
            y + 9.,
            12.,
            if local.is_some() { "Segment" } else { "Easing" },
            if local.is_some() { ACCENT } else { MUTED },
        );
        self.button(
            c,
            Rect::new(x + 134., y + 24., 78., 28.),
            "Linear",
            Tool::Easing(None),
        );
        self.button(
            c,
            Rect::new(x + 134., y + 59., 78., 28.),
            "Ease",
            Tool::Easing(Some([0.42, 0., 0.58, 1.])),
        );
    }
    fn paint_style(&mut self, c: &mut Canvas, x: f32, layer: &Layer) {
        if layer.text.is_some() {
            label(c, x, 174., 12., "Font family", MUTED);
            for (i, name) in ["Sans-serif", "Serif"].iter().enumerate() {
                self.button(
                    c,
                    Rect::new(x + 106. * i as f32, 190., 98., 30.),
                    name,
                    Tool::Font(i == 1),
                );
            }
            label(
                c,
                x,
                246.,
                12.,
                &format!("Weight   {:.0}", layer.weight),
                MUTED,
            );
            for (i, weight) in [300., 400., 500., 600., 700., 800.].into_iter().enumerate() {
                self.button(
                    c,
                    Rect::new(
                        x + 70. * (i % 3) as f32,
                        262. + 35. * (i / 3) as f32,
                        64.,
                        30.,
                    ),
                    &format!("{weight:.0}"),
                    Tool::Weight(weight),
                );
            }
            label(c, x, 347., 12., "Text color", MUTED);
        }
        if layer.asset.is_none() && layer.text.is_none() {
            label(c, x, 172., 12., "Shape", MUTED);
            for (i, name) in ["Box", "Pill", "Tri", "Kite"].into_iter().enumerate() {
                self.button(
                    c,
                    Rect::new(x + i as f32 * 52., 189., 48., 29.),
                    name,
                    Tool::Shape(i),
                );
            }
            if let Some(points) = style::polygon(layer) {
                label(c, x, 244., 12., &format!("{} nodes", points.len()), MUTED);
                self.button(
                    c,
                    Rect::new(x + 90., 229., 54., 29.),
                    "+ Node",
                    Tool::ChangeNodes(true),
                );
                self.button(
                    c,
                    Rect::new(x + 150., 229., 54., 29.),
                    "− Node",
                    Tool::ChangeNodes(false),
                );
            }
            let gradient = style::Gradient::parse(&layer.color);
            self.button(
                c,
                Rect::new(x, 274., 98., 30.),
                if gradient.is_some() {
                    "Use solid"
                } else {
                    "+ Gradient"
                },
                Tool::Gradient,
            );
            if let Some(g) = gradient {
                self.button(
                    c,
                    Rect::new(x + 106., 274., 98., 30.),
                    &format!("Angle  {:.0}°", g.angle),
                    Tool::Angle,
                );
                for (i, add) in [false, true].into_iter().enumerate() {
                    if (add && g.stops.len() < 6) || (!add && g.stops.len() > 2) {
                        self.button(
                            c,
                            Rect::new(x + 146. + i as f32 * 30., 316., 27., 29.),
                            if add { "+" } else { "−" },
                            Tool::StopCount(add),
                        );
                    }
                }
                for (i, color) in g.stops.iter().enumerate() {
                    let r = Rect::new(x + i as f32 * 24., 319., 19., 24.);
                    fill(c, r, 6., color.split_whitespace().next().unwrap());
                    if i == self.stop.min(g.stops.len() - 1) {
                        outline(c, r.inset(-2.), ACCENT)
                    }
                    self.targets.push((r, Tool::Stop(i)));
                }
            }
        }
        if layer.asset.is_none() {
            for (i, color) in COLORS.iter().enumerate() {
                let r = Rect::new(x + i as f32 * 35., 360., 28., 27.);
                fill(c, r, 6., color);
                self.targets.push((r, Tool::Color(i)));
            }
        }
        label(c, x, 417., 12., "Box shadow", MUTED);
        for (i, name) in ["None", "Soft", "Deep"].into_iter().enumerate() {
            self.button(
                c,
                Rect::new(x + i as f32 * 70., 435., 64., 30.),
                name,
                Tool::Shadow(i),
            );
        }
        if let Some((dims, _)) = style::shadow(layer) {
            for (i, name) in ["X", "Y", "Blur"].into_iter().enumerate() {
                self.button(
                    c,
                    Rect::new(x + i as f32 * 70., 474., 64., 28.),
                    &format!("{name}  {:.0}", dims[i]),
                    Tool::ShadowField(i),
                );
            }
        }
    }
    fn paint_boards(&mut self, c: &mut Canvas, x: f32) {
        label(c, x, 172., 12., "Responsive artboards", MUTED);
        for i in 0..self.project.boards.len() {
            let [w, h] = self.project.boards[i];
            self.button(
                c,
                Rect::new(
                    x + (i % 2) as f32 * 106.,
                    192. + (i / 2) as f32 * 38.,
                    98.,
                    31.,
                ),
                &format!("{w} × {h}"),
                Tool::Board(i),
            );
        }
        let [w, h] = self.project.boards[self.board_index];
        label(
            c,
            x,
            369.,
            12.,
            if self.board_index == 0 {
                "Design size"
            } else {
                "Preview size"
            },
            MUTED,
        );
        self.button(
            c,
            Rect::new(x, 388., 98., 32.),
            &format!("W   {w}"),
            Tool::Dimension(0),
        );
        self.button(
            c,
            Rect::new(x + 106., 388., 98., 32.),
            &format!("H   {h}"),
            Tool::Dimension(1),
        );
        if self.project.boards.len() < 8 {
            self.button(c, Rect::new(x, 436., 98., 32.), "+ Board", Tool::AddBoard);
        }
        if self.board_index > 0 {
            self.button(
                c,
                Rect::new(x + 106., 436., 98., 32.),
                "Remove",
                Tool::RemoveBoard,
            );
        }
        label(c, x, 498., 12., "Scrub W or H to resize.", MUTED);
        label(c, x, 519., 12., "Edit on the first board.", MUTED);
    }
}

impl Studio {
    fn paint_binding(&mut self, c: &mut Canvas, x: f32, layer: &Layer) {
        label(c, x, 176., 12., "Rust component binding", MUTED);
        if self.selection.len() != 1 {
            label(c, x, 210., 12., "Select a single layer.", TEXT);
            return;
        }
        for (i, kind) in Kind::ALL
            .into_iter()
            .filter(|k| k.supports(layer))
            .enumerate()
        {
            let rect = Rect::new(
                x + (i % 3) as f32 * 70.,
                196. + (i / 3) as f32 * 38.,
                64.,
                31.,
            );
            self.button(c, rect, kind.label(), Tool::Bind(kind));
        }
        let hint = match self.kind {
            Kind::Click => "Event name  ·  Open",
            Kind::Toggle => "Button  ·  bool field",
            Kind::Slider => "Slider  ·  f32 field",
            Kind::Visible => "Visibility  ·  bool field",
            _ => "Text property  ·  title",
        };
        label(c, x, 293., 12., hint, MUTED);
        let field = Rect::new(x, 312., 204., 42.);
        fill(c, field, 6., DARK.secondary);
        self.binding_name.draw(c, field);
        self.button(
            c,
            Rect::new(x, 367., 98., 31.),
            "Apply",
            Tool::SetBinding(true),
        );
        self.button(
            c,
            Rect::new(x + 106., 367., 98., 31.),
            "Clear",
            Tool::SetBinding(false),
        );
        let status = if let Some(b) = &layer.binding {
            format!("{}   ·   {}", b.kind.label(), b.name)
        } else {
            "No binding".into()
        };
        label(
            c,
            x,
            429.,
            12.,
            &status.chars().take(28).collect::<String>(),
            ACCENT,
        );
        label(c, x, 470., 12., "Canvas uses sample content.", MUTED);
        label(c, x, 492., 12., "Export generates postcard.rs.", MUTED);
    }
}

#[test]
fn hierarchy_keeps_noncontiguous_children_under_their_parent() {
    let mut s = Studio::new();
    s.project.layers.truncate(3);
    s.project.layers[0].groups = vec![8, 4];
    s.project.layers[2].groups = vec![8];
    assert_eq!(
        s.library_entries(),
        [
            Entry::Group(8, 0),
            Entry::Layer(2, 1),
            Entry::Group(4, 1),
            Entry::Layer(0, 2),
            Entry::Layer(1, 0)
        ]
    );
    s.collapsed.insert(8);
    assert_eq!(
        s.library_entries(),
        [Entry::Group(8, 0), Entry::Layer(1, 0)]
    );
}
