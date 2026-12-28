//! Run with cargo run --locked --release --example widget_bench.
use canto_canvas::{
    paint::{Canvas, Rect},
    shader::viewport,
    ui::Pointer,
    widgets::{
        Widgets,
        data::{Cell, Item, Table, Tree},
    },
    window::Gpu,
};
use std::time::Instant;
fn sample(name: &str, mut op: impl FnMut(usize)) {
    let mut times = Vec::with_capacity(120);
    for i in 0..140 {
        let start = Instant::now();
        let repetitions = if name == "dropdown" { 1 } else { 32 };
        for j in 0..repetitions {
            op(i * repetitions + j);
        }
        let elapsed = start.elapsed().as_secs_f64() * 1e6 / repetitions as f64;
        if i >= 20 {
            times.push(elapsed)
        }
    }
    times.sort_by(f64::total_cmp);
    println!("{name},{:.3},{:.3}", times[59], times[113]);
}
fn main() {
    let mut tree = Tree::new(
        (0..100_000)
            .map(|id| Item {
                id,
                label: id.to_string(),
                branch: id == 99_999,
            })
            .collect(),
        24.,
    )
    .unwrap();
    assert!(tree.toggle(99_999));
    tree.resolve(
        99_999,
        Some(vec![Item {
            id: 100_000,
            label: "Child".into(),
            branch: false,
        }]),
    )
    .unwrap();
    sample("tree", |i| {
        tree.toggle(99_999);
        assert_eq!(tree.visible().len(), 100_000 + i % 2)
    });
    let mut table = Table::new(
        &["Name", "Value"],
        (0..100_000)
            .map(|id| (id, vec![id.to_string(), "x".into()]))
            .collect(),
        24.,
    )
    .unwrap();
    sample("edit", |i| {
        assert!(table.edit(
            Cell { row: 42, column: 1 },
            if i % 2 == 0 { "y" } else { "x" }
        ))
    });
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut c, "target", 640, 480).unwrap();
    let mut widgets = Widgets::default();
    let mut selected = 0;
    let items = vec!["Choice"; 256];
    let render = |widgets: &mut Widgets, c: &mut Canvas, selected: &mut usize| {
        c.frame(&gpu, &target, 1., |c, area| {
            widgets.draw(c, area, |p| {
                p.dropdown(1, Rect::new(20., 10., 180., 32.), &items, selected);
            })
        });
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
    };
    render(&mut widgets, &mut c, &mut selected);
    widgets.pointer(40., 20., Pointer::Down);
    widgets.pointer(40., 20., Pointer::Up);
    sample("dropdown", |_| {
        render(&mut widgets, &mut c, &mut selected);
        assert!(widgets.is_open())
    });
}
