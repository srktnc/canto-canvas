//! CSS declaration resolution without a UI tree or rendering backend.
mod colors;
pub mod wide;
pub use colors::rgba;
mod functions;
pub use functions::expand;

#[test]
fn edge_memory_and_interpolation() {
    let mut map = std::collections::HashMap::new();
    wide::remember_edges(&mut map, "margin", "1px 2px");
    assert_eq!(
        wide::resolve("inherit".into(), "margin", Some(&map)).unwrap(),
        "1px 2px 1px 2px"
    );
    assert_eq!(
        rgba("color-mix(in srgb, red 75%, blue)").unwrap(),
        [191, 0, 64, 255]
    );
}
