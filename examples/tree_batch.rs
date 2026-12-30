//! Compare inserting lazy tree responses at once and one at a time.
use canto_canvas::widgets::data::{Item, Tree};
fn main() {
    let item = |id, branch| Item {
        id,
        branch,
        label: format!("item {id}"),
    };
    let mut tree = Tree::new((0..10000).map(|n| item(n, true)).collect(), 20.).unwrap();
    let data = (0..64)
        .map(|i| {
            assert!(tree.toggle(i));
            (i, vec![item(10000 + i, false)])
        })
        .collect::<Vec<_>>();
    let now = std::time::Instant::now();
    if std::env::args().any(|s| s == "--individual") {
        for (id, items) in data {
            tree.resolve(id, Some(items)).unwrap();
        }
    } else {
        tree.resolve_batch(data).unwrap();
    }
    let ns = now.elapsed().as_nanos();
    assert_eq!(tree.visible().len(), 10064);
    for i in 0..64 {
        assert_eq!(tree.visible()[2 * i + 1], (10000 + i as u64, 1));
    }
    println!("tree,{ns}");
}
