//! Compare identical requests for a retained, filtered surface with sparse edits.
use canto_canvas::{
    paint::Canvas,
    ui::{Damage, SurfaceCache, Ui},
    window::Gpu,
};
use std::{
    io::{self, BufRead, Write},
    time::{Duration, Instant},
};
fn main() {
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&g);
    let mut ui=Ui::parse("<Window><Panel><Text id='label'>Output</Text></Panel></Window>",
    "Window{background:#13151d;padding:32px}Panel{filter:blur(2px);background-image:linear-gradient(45deg,#5567af,#20ad8f);height:300px;border-radius:16px}Text{font-size:40px;height:100px;color:white}").unwrap();
    let mut cache = SurfaceCache::default();
    let mut draw = |i: u64| {
        if i.is_multiple_of(60) {
            ui.set_text("label", &format!("Output {i}"));
        }
        let damage = cache
            .render(
                &g,
                &mut c,
                &mut ui,
                [800, 480],
                1.,
                Duration::from_millis(i * 16),
            )
            .unwrap();
        if damage != Damage::Clean {
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        damage
    };
    for i in 0..20 {
        draw(i);
    }
    let mut input = io::stdin().lock();
    let mut barrier = String::new();
    println!("ready");
    io::stdout().flush().unwrap();
    input.read_line(&mut barrier).unwrap();
    let start = Instant::now();
    let mut frames = 0;
    for i in 60..660 {
        if draw(i) != Damage::Clean {
            frames += 1
        }
    }
    println!("{frames},{:.4}", start.elapsed().as_secs_f64() * 1000.);
    io::stdout().flush().unwrap();
    input.read_line(&mut barrier).unwrap();
}
