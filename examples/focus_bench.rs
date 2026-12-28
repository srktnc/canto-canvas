//! Time a logical Tab event, excluding initial parsing, layout and painting.
use canto_canvas::prelude::*;
fn main() {
    for explicit in [false, true] {
        let xml = (0..10000)
            .map(|i| {
                let attr = if explicit {
                    format!("tabindex='{}'", (i * 17) % 200)
                } else {
                    String::new()
                };
                format!("<Button id='b{i}' {attr}/>")
            })
            .collect::<String>();
        let mut ui = Ui::parse(&format!("<Window>{xml}</Window>"), "Button{height:10px}").unwrap();
        ui.try_layout(160., 100000.).unwrap();
        let mut events = Events::default();
        let mut times = vec![];
        for i in 0..140 {
            let start = std::time::Instant::now();
            events.key(
                &mut ui,
                Key::Named(NamedKey::Tab),
                ModifiersState::empty(),
                true,
            );
            let elapsed = start.elapsed();
            if i >= 20 {
                times.push(elapsed)
            }
            assert!(ui.focused_id().is_some());
        }
        times.sort_unstable();
        println!(
            "{explicit},{:.3},{:.3}",
            times[59].as_secs_f64() * 1e6,
            times[113].as_secs_f64() * 1e6
        )
    }
}
