//! Run each size in a fresh process so peak RSS includes parsing and restyling.
use canto_canvas::ui::{Element, Ui};
use std::time::Instant;

fn main() {
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    assert!((16..=100_000).contains(&n) && n.is_multiple_of(2));
    let xml = format!(
        "<Window>{}</Window>",
        "<Box/><Box class='alt'/>".repeat(n / 2)
    );
    let css = "Window {display:grid;grid-template-columns:repeat(400,3px); grid-auto-rows:3px}
        Box {background:red;border-radius:1px}
        .alt {background:blue}
        @media (min-width:1200px) { Box {background:green} .alt {background:orange} }";
    let start = Instant::now();
    let mut ui = Ui::parse(&xml, css).unwrap();
    let parsed = start.elapsed();
    let start = Instant::now();
    ui.try_layout(1100., 800.).unwrap();
    let layout = start.elapsed();
    assert_eq!(ui.elements().len(), n + 1);
    for i in 1..=n {
        assert_eq!(
            ui.computed(i)["background"],
            if i % 2 == 1 { "red" } else { "blue" }
        );
    }
    let start = Instant::now();
    ui.try_layout(1280., 800.).unwrap();
    let resize = start.elapsed();
    for i in 1..=n {
        assert_eq!(
            ui.computed(i)["background"],
            if i % 2 == 1 { "green" } else { "orange" }
        );
        let r = ui.elements()[i].bounds;
        assert_eq!(
            (r.x, r.y, r.w, r.h),
            (
                ((i - 1) % 400 * 3) as f32,
                ((i - 1) / 400 * 3) as f32,
                3.,
                3.
            )
        );
    }
    println!(
        "{n},{},{:.4},{:.4},{:.4}",
        std::mem::size_of::<Element>(),
        parsed.as_secs_f64() * 1000.,
        layout.as_secs_f64() * 1000.,
        resize.as_secs_f64() * 1000.
    );
}
