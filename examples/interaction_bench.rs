//! Mixed paint, scrolling and relational selectors. Emit nanoseconds per frame.
use canto_canvas::{
    editor::{Editor, rust_syntax},
    paint::{Align, Canvas, Color, DisplayList, Rect, SERIF_FONT},
    ui::Ui,
    window::Gpu,
};
use std::time::Instant;
fn measure(name: &str, mut run: impl FnMut(), gpu: Option<&Gpu>) {
    let mut cpu = Vec::new();
    let mut total = Vec::new();
    for i in 0..140 {
        let t = Instant::now();
        run();
        let encoded = t.elapsed();
        if let Some(g) = gpu {
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        if i >= 20 {
            cpu.push(encoded.as_nanos());
            total.push(t.elapsed().as_nanos());
        }
    }
    cpu.sort_unstable();
    total.sort_unstable();
    println!("{name},{},{},{}", cpu[59], total[59], total[113]);
}
fn main() {
    println!("case,cpu_ns,total_ns,p95_ns");
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&g);
    let t = canto_canvas::shader::viewport(&g, &mut c, "test", 960, 720).unwrap();

    for case in ["mixed_labels", "custom_face"] {
        if case == "custom_face" {
            c.sans = c.cached_font(42, SERIF_FONT).unwrap();
        }
        let mut list = DisplayList::default();
        for i in 0..120 {
            list.fill(
                Rect::new((i % 4) as f32 * 240., (i / 4) as f32 * 24., 236., 22.),
                2.,
                Color::hex("201c28"),
            );
        }
        for i in 0..120 {
            list.label(
                Rect::new((i % 4) as f32 * 240., (i / 4) as f32 * 24., 236., 22.),
                "Inspector Transform",
                14.,
                Color::white(),
                Align::Center,
            );
        }
        measure(
            case,
            || c.frame(&g, &t, 1., |c, _| list.replay(c).unwrap()),
            Some(&g),
        );
    }
    // Custom font registration disables retained editor surfaces.
    let mut c = Canvas::new(&g);
    let t = canto_canvas::shader::viewport(&g, &mut c, "editor", 960, 720).unwrap();
    let mut editor = Editor::new(&"let title = 15; // editor\n".repeat(1000), true);
    editor.highlight = Some(rust_syntax);
    editor.line_numbers = true;
    let mut y = 0;
    measure(
        "scroll",
        || {
            y += 24;
            editor.scroll_to_y(y as f32);
            c.frame(&g, &t, 1., |c, r| editor.draw(c, r));
        },
        Some(&g),
    );
    let xml = format!(
        "<Root>{}<Row><Box id='a'/><Box/></Row>{}</Root>",
        "<Row><Box/><Box/></Row>".repeat(400),
        "<Row><Box/><Box/></Row>".repeat(400)
    );
    for (name, selector) in [("has", "Row:has(.on)"), ("sibling", ".on + Box")] {
        let mut ui = Ui::parse(
            &xml,
            &format!("Row,Box{{height:10px}}{selector}{{background:red}}"),
        )
        .unwrap();
        ui.try_layout(600., 8010.).unwrap();
        let mut toggle = false;
        measure(
            name,
            || {
                toggle = !toggle;
                assert!(ui.set_class("a", if toggle { "on" } else { "" }));
                ui.try_layout(600., 8010.).unwrap();
            },
            None,
        );
    }

    let xml = format!(
        "<Root><Button id='a'/><Button id='b'/>{}</Root>",
        "<Box/>".repeat(2400)
    );
    let mut ui = Ui::parse(
        &xml,
        "Box,Button{height:10px}Button:focus-visible{color:red}",
    )
    .unwrap();
    ui.try_layout(600., 24500.).unwrap();
    let mut events = canto_canvas::ui::events::Events::default();
    let mut toggle = false;
    measure(
        "focus",
        || {
            toggle = !toggle;
            assert!(events.focus(&mut ui, if toggle { "a" } else { "b" }));
            ui.try_layout(600., 24500.).unwrap();
        },
        None,
    );
}
