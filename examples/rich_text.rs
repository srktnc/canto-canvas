//! Direct editing of a styled paragraph. Pass an output path to save a PNG.
use canto_canvas::{
    editor::RichEditor,
    paint::{Canvas, Color, Paint},
    snapshot,
    ui::{
        Pointer, Ui,
        text::{Paragraph, SpanStyle},
    },
    window::{self, Gpu, Scene},
};
use unicode_segmentation::UnicodeSegmentation;
use winit::{
    event::{Ime, MouseButton, WindowEvent},
    keyboard::{Key, ModifiersState, NamedKey},
    window::Window,
};

struct Study {
    canvas: Canvas,
    ui: Ui,
    editor: RichEditor,
    clip: Option<Paragraph>,
    cursor: (f32, f32),
    mods: ModifiersState,
}
impl Study {
    fn new(g: &Gpu) -> Self {
        let mut ui=Ui::parse(
            "<Window><Text id='tag'>CANTO    /    FIELD NOTES</Text><Text id='page'/><Text id='help'>Drag to select   ·   Ctrl or ⌘ + B, I, U to format   ·   C, V in-app copy and paste   ·   Z undo</Text></Window>",
            &canto_canvas::shadcn::DARK.application("Window{background:var(--cn-bg);padding:56px;gap:22px}Text{user-select:none;color:#bbbed0;font-size:15px;height:30px}#tag{color:#80d9c3;letter-spacing:2px;font-weight:700}#page{user-select:text;flex-grow:1;min-height:240px;padding:40px;background:#f8f6ef;border-radius:14px;color:#30343d;font-size:24px;line-height:1.5;overflow:hidden}")).unwrap();
        let mut p = Paragraph::new();
        p.push_text(
            "A walk by the water\n",
            SpanStyle {
                size: Some(38.),
                weight: Some(760.),
                ..Default::default()
            },
        )
        .push_text(
            "Before sunrise, the ferry slips past the pier. ",
            Default::default(),
        )
        .push_text(
            "Two gulls ride its wake.",
            SpanStyle {
                italic: Some(true),
                color: Some(Color::hex("11695f")),
                ..Default::default()
            },
        )
        .push_text("\n\nWrite the next line here.", Default::default());
        let editor = RichEditor::new(p, 64).unwrap();
        editor.mount(&mut ui, "page").unwrap();
        ui.layout(960., 640.);
        let end = editor.paragraph().text().len();
        ui.select_text("page", end, end);
        Self {
            canvas: Canvas::new(g),
            ui,
            editor,
            clip: None,
            cursor: (0., 0.),
            mods: ModifiersState::default(),
        }
    }
    fn edit(&mut self, key: &Key, text: Option<&str>, shortcut: bool) -> Result<(), String> {
        let Some(mut r) = self.ui.selection_range("page") else {
            return Ok(());
        };
        let source = self.editor.paragraph().text();
        let prev = || {
            source[..r.start]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i)
        };
        let next = || {
            source[r.end..]
                .graphemes(true)
                .next()
                .map_or(r.end, |s| r.end + s.len())
        };
        let selection = if shortcut {
            let Key::Character(name) = key else {
                return Ok(());
            };
            match name.to_lowercase().as_str() {
                "a" => 0..source.len(),
                "b" | "i" | "u" => {
                    self.editor
                        .format(r.clone(), |style| match name.to_lowercase().as_str() {
                            "b" => {
                                style.weight = Some(if style.weight.unwrap_or(400.) >= 650. {
                                    400.
                                } else {
                                    750.
                                })
                            }
                            "i" => style.italic = Some(!style.italic.unwrap_or(false)),
                            _ => style.underline = Some(!style.underline.unwrap_or(false)),
                        })?;
                    r
                }
                "c" => {
                    self.clip = Some(self.editor.copy(r)?);
                    return Ok(());
                }
                "v" => {
                    let Some(clip) = &self.clip else {
                        return Ok(());
                    };
                    let end = r.start + clip.text().len();
                    self.editor.replace(r, clip)?;
                    end..end
                }
                "z" => {
                    if self.mods.shift_key() {
                        self.editor.redo();
                    } else {
                        self.editor.undo();
                    }
                    let end = self.editor.paragraph().text().len();
                    end..end
                }
                _ => return Ok(()),
            }
        } else {
            let input = match key {
                Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) => {
                    let pos = if matches!(key, Key::Named(NamedKey::ArrowLeft)) {
                        prev()
                    } else {
                        next()
                    };
                    self.ui.select_text("page", pos, pos);
                    return Ok(());
                }
                Key::Named(NamedKey::Backspace) => {
                    if r.is_empty() {
                        r.start = prev();
                    }
                    ""
                }
                Key::Named(NamedKey::Delete) => {
                    if r.is_empty() {
                        r.end = next();
                    }
                    ""
                }
                Key::Named(NamedKey::Enter) => "\n",
                _ => match text {
                    Some(t) if !t.chars().any(char::is_control) => t,
                    _ => return Ok(()),
                },
            };
            let end = r.start + input.len();
            self.editor.type_text(r, input)?;
            end..end
        };
        self.editor.mount(&mut self.ui, "page")?;
        self.ui.select_text("page", selection.start, selection.end);
        Ok(())
    }
}
impl Scene for Study {
    fn mounted(&mut self, w: &Window) {
        w.set_ime_allowed(true);
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        let (x, y) = self.cursor;
        match e {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.cursor = (p.x, p.y);
                self.ui.pointer(p.x, p.y, Pointer::Move);
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                self.ui.pointer(
                    x,
                    y,
                    if state.is_pressed() {
                        Pointer::Down
                    } else {
                        Pointer::Up
                    },
                );
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::Ime(Ime::Commit(t)) => {
                if let Err(e) = self.edit(&Key::Character(t.as_str().into()), Some(&t), false) {
                    eprintln!("{e}")
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                let command = if cfg!(target_os = "macos") {
                    self.mods.super_key()
                } else {
                    self.mods.control_key()
                };
                if let Err(e) = self.edit(&event.logical_key, event.text.as_deref(), command) {
                    eprintln!("{e}")
                }
            }
            _ => return,
        }
        w.request_redraw();
    }
    fn render(&mut self, g: &Gpu, t: &wgpu::Texture, scale: f32) {
        self.canvas.frame(g, t, scale, |c, r| {
            self.ui.layout(r.w, r.h);
            self.ui.draw(c, |_, _| {});
            if let Some(caret) = self.ui.paragraph_caret("page") {
                c.rect(caret, 0., &Paint::color(Color::hex("136d64")));
            }
        });
    }
}
fn main() {
    if let Some(path) = std::env::args_os().nth(1) {
        snapshot(path, 1040, 660, 1., Study::new).unwrap();
    } else {
        window::run("Canto · Field notes", Study::new).unwrap();
    }
}
#[test]
#[ignore = "requires a GPU"]
fn format_type_paste_and_undo() {
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut s = Study::new(&g);
    let frame = canto_canvas::shader::viewport(&g, &mut s.canvas, "rich", 1040, 660).unwrap();
    s.render(&g, &frame, 1.);
    let caret = s.ui.paragraph_caret("page").unwrap();
    assert!(caret.y > 0.);
    assert!(s.ui.select_text("page", 0, 1));
    for k in ["b", "c"] {
        s.edit(&Key::Character(k.into()), None, true).unwrap();
    }
    let old = s.editor.paragraph().text().to_string();
    s.edit(&Key::Character("ü".into()), Some("ü"), false)
        .unwrap();
    s.edit(&Key::Character("v".into()), None, true).unwrap();
    assert!(s.editor.paragraph().text().starts_with("üA"));
    for _ in 0..2 {
        s.edit(&Key::Character("z".into()), None, true).unwrap();
    }
    assert_eq!(s.editor.paragraph().text(), old);
    s.render(&g, &frame, 1.);
}
