//! A draft owns its preview, local text histories and validation errors.
//! Applying replaces one document state, canceling drops the whole draft.
use super::*;
use canto_canvas::editor::Span;

pub struct Draft {
    pub editors: [Editor; 2],
    pub tab: usize,
    pub preview: Ui,
    pub error: Option<String>,
    candidate: Option<Project>,
    pub boards: Vec<[u16; 2]>,
}
fn highlight(_row: usize, line: &str) -> Vec<Span> {
    let start = line.len() - line.trim_start().len();
    let mut spans = Vec::new();
    let mut mark = |range, ink| {
        spans.push(Span {
            range,
            ink: Color::hex(ink),
            underline: false,
        })
    };
    if line.trim_start().starts_with('<') {
        if let Some(end) = line.find('>') {
            mark(start..end + 1, "c6aeff");
        }
        if let Some(i) = line.rfind("</")
            && i > start
        {
            mark(i..line.len(), "c6aeff")
        }
    } else if let Some(colon) = line.find(':') {
        if start < colon {
            mark(start..colon, "bda9fd")
        }
        if let Some(end) = line.rfind(';')
            && end > colon + 1
        {
            mark(colon + 1..end, "ffbf99")
        }
    } else if let Some(end) = line.find('{')
        && end > start
    {
        mark(start..end, "73ddc7");
    }
    spans
}

impl Draft {
    pub fn new(project: &Project) -> Result<Self, String> {
        let (xml, css) = project.source();
        let editors = [xml, css].map(|s| {
            let mut e = Editor::new(&s, true);
            e.line_numbers = true;
            e.highlight = Some(highlight);
            e
        });
        Ok(Self {
            editors,
            tab: 1,
            preview: project.view()?,
            candidate: Some(project.clone()),
            boards: project.boards.clone(),
            error: None,
        })
    }

    fn refresh(&mut self, available_assets: usize) {
        let result = Project::from_sources(
            self.editors[0].document.text(),
            self.editors[1].document.text(),
        )
        .and_then(|p| {
            if p.layers
                .iter()
                .filter_map(|l| l.asset)
                .any(|i| i >= available_assets)
            {
                return Err("Import the referenced image in Design first".into());
            }
            let view = p.view()?;
            Ok((p, view))
        });
        match result {
            Ok((project, view)) => {
                self.preview = view;
                self.boards = project.boards.clone();
                self.candidate = Some(project);
                self.error = None;
            }
            Err(message) => {
                self.candidate = None;
                self.error = Some(message);
            }
        }
    }
}

impl Studio {
    pub fn begin_source(&mut self) {
        self.playing = None;
        self.drag = None;
        match Draft::new(&self.project) {
            Ok(draft) => self.draft = Some(draft),
            Err(e) => self.message = e,
        }
    }
    pub fn apply_source(&mut self) {
        if let Some(mut draft) = self.draft.take() {
            let Some(project) = draft.candidate.take() else {
                self.draft = Some(draft);
                return;
            };
            self.playing = None;
            self.checkpoint();
            self.project = project;
            self.view = draft.preview;
            self.board_index %= self.project.boards.len();
            self.select(self.selected.min(self.project.layers.len() - 1));
            self.scroll = 0;
            self.message = "Applied source changes. Undo restores the previous document.".into();
        }
    }
    pub fn draft_event(&mut self, c: &Canvas, w: &Window, event: &WindowEvent) {
        let Some(draft) = &mut self.draft else { return };
        let active = &mut draft.editors[draft.tab];
        if let WindowEvent::KeyboardInput { event, .. } = event
            && event.state.is_pressed()
        {
            match event.logical_key {
                Key::Named(NamedKey::Escape) => {
                    active.focus(w, false);
                    self.board_index %= self.project.boards.len();
                    self.draft = None;
                    self.playing = None;
                    return;
                }
                Key::Named(NamedKey::Enter) if self.mods.super_key() || self.mods.control_key() => {
                    active.focus(w, false);
                    self.apply_source();
                    return;
                }
                _ => (),
            }
        }
        let rev = active.document.revision();
        if let WindowEvent::ModifiersChanged(m) = event {
            self.mods = m.state()
        }
        if active.event(c, w, event) {
            if active.focused() {
                active.synchronize_ime(w)
            }
            if rev != active.document.revision() {
                draft.refresh(self.assets.len())
            }
            return;
        }
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.pointer = (p.x, p.y);
                let button = self.targets.iter().any(|(r, _)| inside(*r, self.pointer));
                w.set_cursor(if button {
                    winit::window::CursorIcon::Pointer
                } else {
                    winit::window::CursorIcon::Default
                });
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let Some((_, tool)) = self
                    .targets
                    .iter()
                    .rev()
                    .find(|(r, _)| inside(*r, self.pointer))
                else {
                    return;
                };
                match tool {
                    Tool::Tab(i) => draft.tab = *i,
                    Tool::Apply => self.apply_source(),
                    Tool::Cancel => {
                        self.board_index %= self.project.boards.len();
                        self.draft = None;
                        self.playing = None;
                    }
                    Tool::Play => self.start(),
                    Tool::Size => self.board_index = (self.board_index + 1) % draft.boards.len(),
                    _ => (),
                }
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canto_canvas::editor::Document;
    #[test]
    fn drafts_are_atomic_and_keep_last_good_preview() {
        let mut s = Studio::new();
        s.begin_source();
        let draft = s.draft.as_mut().unwrap();
        let css = draft.editors[1]
            .document
            .text()
            .replace("opacity: 1;", "opacity: 0.5;");
        draft.editors[1].document = Document::new(&css, true);
        draft.refresh(0);
        assert_eq!(draft.preview.computed(1)["opacity"], "0.5");
        draft.editors[1].document = Document::new("invalid", true);
        draft.refresh(0);
        assert_eq!(draft.preview.computed(1)["opacity"], "0.5");
        assert!(draft.error.is_some());
        s.apply_source();
        assert!(s.draft.is_some());
        assert!(s.undo.is_empty());
        assert_eq!(s.project.layers[0].opacity, 1.);
        let draft = s.draft.as_mut().unwrap();
        draft.editors[1].document = Document::new(&css, true);
        draft.refresh(0);
        s.apply_source();
        assert!(s.draft.is_none());
        assert_eq!(s.project.layers[0].opacity, 0.5);
        s.restore(true);
        assert_eq!(s.project.layers[0].opacity, 1.);
    }
}
