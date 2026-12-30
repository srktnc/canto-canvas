#[cfg(feature = "desktop")]
fn main() {
    use canto_canvas::ui::Ui;
    let xml = format!(
        "<Window><Box role='tree'>{}</Box></Window>",
        (0..1000).map(|i|format!("<Button id='item{i}' role='treeitem' aria-level='2' aria-selected='true'>Item</Button>")).collect::<String>()
    );
    let mut ui = Ui::parse(&xml, "Button{height:24px}").unwrap();
    ui.layout(640., 24000.);
    let mut times = Vec::new();
    for i in 0..120 {
        let start = std::time::Instant::now();
        let tree = ui.accessibility_tree(1.5);
        let elapsed = start.elapsed();
        assert_eq!(tree.nodes.len(), 1002);
        assert_eq!(tree.nodes[2].1.is_selected(), Some(true));
        if i >= 20 {
            times.push(elapsed.as_nanos());
        }
    }
    times.sort_unstable();
    println!("items,p50_ns,p95_ns\n1000,{},{}", times[49], times[94]);
}
#[cfg(not(feature = "desktop"))]
fn main() {
    eprintln!("Enable the desktop feature for AccessKit");
}
