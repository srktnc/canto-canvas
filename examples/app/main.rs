//! A field journal with live components and lazy, local reading.
use canto_canvas::{
    application::{
        Context, History, Messages, Resource, ResourceState, Router, load_settings, save_settings,
    },
    live::LiveView,
    paint::Canvas,
    ui::{Action, Pointer, Ui},
    window::{self, Gpu, Scene},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use winit::{
    event::{MouseButton, WindowEvent},
    window::Window,
};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/app");

#[derive(Clone, PartialEq)]
enum Page {
    Index,
    Entry,
}

struct Journal {
    context: Context<'static>,
    router: Router<Page>,
    entry: Resource<String>,
    bookmarked: History<bool>,
    settings: Option<PathBuf>,
    locale: &'static str,
    ui: Ui,
    live: LiveView,
}

impl Journal {
    fn new(settings: Option<PathBuf>) -> Result<Self, String> {
        let mut context = Context::default();
        context.install(|ctx| {
            let mut labels = Messages::new("en");
            labels.add(
                "en",
                [
                    ("section", "FIELD NOTES"),
                    ("read", "Read entry"),
                    ("bookmark", "Bookmark"),
                    ("back", "Back"),
                    ("forward", "Forward"),
                    ("undo", "Undo"),
                    ("saved", "Bookmarked"),
                ],
            );
            labels.add(
                "fr",
                [
                    ("section", "CARNET"),
                    ("read", "Lire"),
                    ("bookmark", "Marquer"),
                    ("back", "Retour"),
                    ("forward", "Suite"),
                    ("undo", "Annuler"),
                    ("saved", "Marqué"),
                ],
            );
            ctx.provide(labels);
        });
        let saved = match &settings {
            Some(path) => load_settings(path).map_err(|e| e.to_string())?,
            None => false,
        };
        let dir = Path::new(DIR);
        let mut live = LiveView::component(dir.join("main.ui"), dir.join("main.css"))
            .with_base_css(canto_canvas::shadcn::LIGHT.application(""));
        let mut ui = Ui::parse("<Window/>", "")?;
        live.poll(live.deadline(), &mut ui, Self::validate)?;
        let mut journal = Self {
            context,
            router: Router::new([("/", Page::Index), ("/notes/:id", Page::Entry)], "/")?,
            entry: Resource::default(),
            bookmarked: History::new(saved, 20),
            settings,
            locale: "en",
            ui,
            live,
        };
        journal.sync();
        Ok(journal)
    }

    fn validate(ui: &mut Ui) -> Result<(), String> {
        for id in [
            "section", "read", "bookmark", "back", "forward", "undo", "language", "status",
            "excerpt",
        ] {
            ui.get(id).ok_or_else(|| format!("missing #{id}"))?;
        }
        ui.try_layout(800., 600.)
    }

    fn sync(&mut self) {
        let labels = self.context.get::<Messages>().unwrap();
        for id in ["section", "read", "bookmark", "back", "forward", "undo"] {
            self.ui.set_text(id, labels.text(self.locale, id));
        }
        let saved = *self.bookmarked.current();
        self.ui.get_mut("bookmark").unwrap().checked = saved;
        self.ui.set_text(
            "status",
            if saved {
                labels.text(self.locale, "saved")
            } else {
                ""
            },
        );
        match self.router.current().page {
            Page::Index => {
                self.ui.set_text("excerpt", "01   /   A walk along the tidal flats. Open the journal to read the field note.");
            }
            Page::Entry => self.entry.with(|state| {
                self.ui.set_text(
                    "excerpt",
                    &state.render(
                        || "Loading…".to_owned(),
                        |text| text.trim().to_owned(),
                        |_| "Could not open this note. Choose Read entry to try again.".to_owned(),
                    ),
                );
            }),
        }
    }

    fn action(&mut self, action: Action) {
        let Action::Click(id) = action else { return };
        let edited = match id.as_str() {
            "read" => {
                self.router.navigate("/notes/shore").unwrap();
                let reply = self.entry.start();
                std::thread::spawn(move || {
                    let text = std::fs::read_to_string(Path::new(DIR).join("shore.txt"));
                    reply.finish(text.map_err(|e| e.to_string()));
                });
                false
            }
            "back" => {
                self.router.back();
                false
            }
            "forward" => {
                self.router.forward();
                false
            }
            "language" => {
                self.locale = if self.locale == "en" { "fr" } else { "en" };
                false
            }
            "bookmark" => self.bookmarked.push(!self.bookmarked.current()),
            "undo" => self.bookmarked.undo(),
            _ => return,
        };
        self.sync();
        if edited
            && let Some(path) = &self.settings
            && let Err(e) = save_settings(path, self.bookmarked.current())
        {
            self.ui.set_text("status", "Save failed");
            eprintln!("settings: {e}");
        }
    }
}

struct App {
    journal: Journal,
    canvas: Canvas,
    cursor: (f32, f32),
}
impl Scene for App {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let ui = &mut self.journal.ui;
        self.canvas.frame(gpu, target, scale, |canvas, r| {
            ui.layout(r.w, r.h);
            ui.draw(canvas, |_, _| {});
        });
    }
    fn animating(&self) -> bool {
        self.journal.ui.animating()
    }
    fn wake(&mut self, window: &Window) -> Option<Instant> {
        let journal = &mut self.journal;
        let now = Instant::now();
        let changed = journal
            .live
            .poll(now, &mut journal.ui, Journal::validate)
            .unwrap_or_else(|error| {
                eprintln!("{error}");
                false
            });
        if journal.entry.poll() || changed {
            journal.sync();
            window.request_redraw();
        }
        let deadline = journal.live.deadline();
        Some(
            if journal.entry.with(|s| matches!(s, ResourceState::Loading)) {
                deadline.min(now + Duration::from_millis(16))
            } else {
                deadline
            },
        )
    }
    fn event(&mut self, window: &Window, event: WindowEvent) {
        let phase = match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(window.scale_factor());
                self.cursor = (p.x, p.y);
                Pointer::Move
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                if state.is_pressed() {
                    Pointer::Down
                } else {
                    Pointer::Up
                }
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                self.journal.ui.cancel();
                window.request_redraw();
                return;
            }
            _ => return,
        };
        if let Some(action) = self.journal.ui.pointer(self.cursor.0, self.cursor.1, phase) {
            self.journal.action(action);
        }
        window.request_redraw();
    }
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let path = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("--settings") => Some(PathBuf::from(args.next().expect("expected settings path"))),
        _ => None,
    };
    window::run("Canto · Field notes", move |gpu| App {
        journal: Journal::new(path.clone()).expect("load journal"),
        canvas: Canvas::new(gpu),
        cursor: (-1., -1.),
    })
    .unwrap();
}

#[test]
fn journal_navigation_settings_and_live_layout() {
    let mut journal = Journal::new(None).unwrap();
    journal.ui.try_layout(800., 600.).unwrap();
    let (x, y) = journal.ui.get("bookmark").unwrap().bounds.center();
    journal.ui.pointer(x, y, Pointer::Down);
    let action = journal.ui.pointer(x, y, Pointer::Up).unwrap();
    journal.action(action);
    assert!(journal.ui.get("bookmark").unwrap().checked);
    journal.action(Action::Click("undo".into()));
    assert!(!journal.ui.get("bookmark").unwrap().checked);
    journal.action(Action::Click("language".into()));
    assert_eq!(journal.ui.get("read").unwrap().text, "Lire");
    journal.action(Action::Click("read".into()));
    let stop = Instant::now() + Duration::from_secs(2);
    while !journal.entry.poll() {
        assert!(Instant::now() < stop);
        std::thread::sleep(Duration::from_millis(1));
    }
    journal.sync();
    assert!(
        journal
            .ui
            .get("excerpt")
            .unwrap()
            .text
            .contains("sandpipers")
    );
    journal.action(Action::Click("back".into()));
    assert_eq!(journal.router.current().path, "/");
    journal.action(Action::Click("forward".into()));
    assert_eq!(journal.router.current().params["id"], "shore");
}
