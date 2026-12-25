mod project;
use project::*;
fn main() {
    let path = std::env::args_os()
        .nth(1)
        .expect("expected a new output directory");
    Project::default()
        .export(std::path::Path::new(&path), &[])
        .unwrap()
}
