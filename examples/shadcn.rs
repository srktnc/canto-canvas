//! Native release planner. Run with --features shadcn, or pass --snapshot FILE.
use canto_canvas::{
    app::App,
    paint::Canvas,
    shadcn::{self, Control},
    ui::Ui,
    window::{Gpu, Scene},
};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Planner {
    dark: bool,
    day: Option<u8>,
    notify: bool,
    tab: usize,
    sent: bool,
}
impl Planner {
    fn view(&self) -> Result<Ui, String> {
        let status = if self.sent {
            "Scheduled"
        } else {
            "Ready for review"
        };
        let day = self.day.unwrap_or(18);
        let view = format!(
            r#"<Window id="root" class="{}">
         <Row class="top"><Text class="brand">Canto</Text><Text class="sub fill"> /  Workspace</Text>{}</Row>
         <Text class="headline">Release planner</Text>
         <Text class="sub">Plan a handoff for your team.</Text>
         <Row class="columns">
          <Box class="panel details"><Row><Text class="title fill">Desktop app</Text><Text class="badge success">{status}</Text></Row>
          {}<Text class="copy">{}</Text>
          <Row><Text class="fill sub">Readiness</Text><Text>75%</Text></Row>{}
          <Box class="separator"/>{}
          <Row class="actions"><Box class="fill"/>{}{}</Row></Box>
          <Box class="panel dates"><Text class="title">June 2026</Text><Row class="week">{}</Row>{}
          <Box class="separator"/><Text id="date" class="sub" role="status">Selected date  ·  June {day}, 2026</Text></Box>
         </Row></Window>"#,
            if self.dark { "dark" } else { "" },
            Control::Outline.view("theme", if self.dark { "Light mode" } else { "Dark mode" }),
            shadcn::tabs("nav", &["Overview", "Review"], self.tab),
            if self.tab == 0 {
                "Native build  ·  macOS, Windows and Linux"
            } else {
                "3 of 4 platform checks complete"
            },
            shadcn::progress(75),
            Control::Switch(self.notify).view("notify", "Notify teammates"),
            Control::Outline.view("reset", "Reset"),
            Control::Primary.view("save", "Schedule"),
            ["M", "T", "W", "T", "F", "S", "S"]
                .map(|d| format!("<Text>{d}</Text>"))
                .concat(),
            shadcn::calendar("day", 2026, 6, Some(day))?
        );
        let css = shadcn::stylesheet(
            r#"
        Window{padding:30px 44px;gap:10px} .top{height:46px;margin-bottom:18px;gap:12px}
        .brand{font-weight:730;font-size:21px} .sub{color:var(--muted-foreground)}
        .headline{font-size:34px;font-weight:680} .title{font-size:18px;font-weight:630}
        .columns{margin-top:20px;gap:22px;align-items:stretch}
        .columns .panel{gap:18px;height:390px} .details{flex:1 1 0%} .dates{width:328px}
        .week Text{flex:1 1 0%;font-size:12px;text-align:center;color:var(--muted-foreground)}
        .calendar{height:168px} .actions{margin-top:0;flex-grow:1;align-items:flex-end}
        .tabs .tab{flex:1 1 0%} .badge.success{background:#daf9ed;color:#11694d}
        .copy{font-size:14px} .day.primary{background:#087e65;color:white}
        "#,
        );
        let mut ui = Ui::parse(&view, &css)?;
        ui.set_dark(self.dark);
        ui.set_checked("notify", self.notify);
        Ok(ui)
    }
    fn change(&mut self, id: &str) {
        if id != "theme" && !id.starts_with("nav-") {
            self.sent = false;
        }
        match id {
            "reset" => {
                *self = Self {
                    dark: self.dark,
                    ..Default::default()
                }
            }
            "theme" => self.dark = !self.dark,
            "notify" => self.notify = !self.notify,
            "save" => self.sent = true,
            "nav-0" => self.tab = 0,
            "nav-1" => self.tab = 1,
            _ => {
                if let Some(n) = id.strip_prefix("day-") {
                    self.day = n.parse().ok()
                }
            }
        }
    }
}

struct Still(Ui, Canvas);
impl Scene for Still {
    fn render(&mut self, g: &Gpu, t: &wgpu::Texture, s: f32) {
        self.1.frame(g, t, s, |c, r| {
            self.0.layout(r.w, r.h);
            self.0.draw(c, |_, _| {});
        });
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--bench") {
        let mut samples = Vec::new();
        for i in 0..120 {
            let t = std::time::Instant::now();
            let mut ui = Planner {
                dark: i % 2 == 1,
                ..Default::default()
            }
            .view()?;
            ui.try_layout(960., 640.)?;
            if i >= 20 {
                samples.push(t.elapsed().as_nanos());
            }
        }
        samples.sort_unstable();
        println!(
            "case,p50_ns,p95_ns\nplanner,{},{}",
            samples[49], samples[94]
        );
        return Ok(());
    }
    let state = Planner {
        dark: args.iter().any(|a| a == "--dark"),
        notify: true,
        ..Default::default()
    };
    let mut ui = state.view()?;
    ui.try_layout(960., 640.)?;
    if let Some(pair) = args.windows(2).find(|p| p[0] == "--snapshot") {
        return canto_canvas::snapshot(&pair[1], 960, 640, 1., |g| {
            Still(state.view().unwrap(), Canvas::new(g))
        });
    }
    let state = Rc::new(RefCell::new(state));
    let mut app = App::from_ui(ui)
        .title("Canto · Release planner")
        .size(960, 640);
    for id in ["theme", "reset", "notify", "save", "nav-0", "nav-1"]
        .map(String::from)
        .into_iter()
        .chain((1..=30).map(|i| format!("day-{i}")))
    {
        let state = state.clone();
        app = app.on_click(id.clone(), move |ui| {
            let mut s = state.borrow_mut();
            s.change(&id);
            *ui = s.view().expect("valid planner markup");
        });
    }
    app.run()?;
    Ok(())
}
#[test]
fn date_and_actions() {
    let mut s = Planner::default();
    for id in ["day-28", "theme", "notify", "nav-1", "save"] {
        s.change(id);
    }
    let mut ui = s.view().unwrap();
    ui.try_layout(960., 640.).unwrap();
    assert!(ui.get("date").unwrap().text.contains("28"));
    assert!(ui.get("notify").unwrap().checked);
    assert!(s.sent);
    assert!(ui.get("day-30").unwrap().bounds.w > 10.);
}
