use serde_json::Value;
use std::{fs, process::Command};
fn canto(args: &[&str], success: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_canto"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
#[test]
fn schema_tree_and_safe_diagnostics() {
    let xml = "tests/inline/view.ui";
    let style = "tests/inline/view.css";
    let schema = canto(&["schema", xml, style], true);
    assert_eq!(schema["properties"]["rows"]["items"]["type"], "string");
    let tree = canto(
        &[
            "tree",
            xml,
            style,
            "--size",
            "320x200",
            "--props",
            "tests/inline/data.json",
        ],
        true,
    );
    assert_eq!(tree["nodes"][2]["text"], "Alan");
    assert_eq!(tree["nodes"][2]["parent"], 0);
    let dir = std::env::temp_dir().join(format!("canto-check-json-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("bad.css");
    let dest = dir.join("fixed.css");
    let (input, output) = (src.to_str().unwrap(), dest.to_str().unwrap());
    let css = "/* border-raduis */\nWindow { /* 💡 */ border-raduis: 8px; --x:'border-raduis'; }";
    fs::write(&src, css).unwrap();
    let report = canto(&["check", xml, input, "--json"], false);
    assert_eq!(
        report["corrections"][0]["replacement"], "border-radius",
        "{report}"
    );
    assert_eq!(report["corrections"][0]["line"], 2);
    canto(&["fix", xml, input, "--out", output], true);
    assert_eq!(fs::read_to_string(&src).unwrap(), css);
    assert_eq!(
        fs::read_to_string(&dest).unwrap(),
        css.replace("border-raduis:", "border-radius:")
    );
    assert_eq!(canto(&["check", xml, output, "--json"], true)["ok"], true);
    assert!(
        !Command::new(env!("CARGO_BIN_EXE_canto"))
            .args(["fix", xml, input, "--out", output])
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires a GPU"]
fn snapshot_renders_props_without_a_cargo_project() {
    let dir = std::env::temp_dir().join(format!("canto-direct-preview-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let dest = dir.join("counter.png");
    let props = dir.join("count.json");
    fs::write(&props, r#"{"count":42}"#).unwrap();
    let args = [
        "snapshot",
        "src/bin/templates/app.ui",
        "src/bin/templates/style.css",
        dest.to_str().unwrap(),
        "--props",
        props.to_str().unwrap(),
        "--size",
        "740x600",
    ];
    assert_eq!(canto(&args, true)["width"], 740);
    let image = image::open(&dest).unwrap().into_rgba8();
    assert_eq!(image.dimensions(), (740, 600));
    assert_ne!(image.get_pixel(0, 0), image.get_pixel(200, 200));
    assert!(
        !Command::new(env!("CARGO_BIN_EXE_canto"))
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pixel_diff_reports_exact_bounds_threshold_and_alpha() {
    let dir = std::env::temp_dir().join(format!("canto-diff-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let paths = ["a.png", "b.png", "diff.png"].map(|name| dir.join(name));
    let [a, b, diff] = paths.each_ref().map(|p| p.to_str().unwrap());
    let mut bitmap = image::RgbaImage::new(10, 8);
    bitmap.save(a).unwrap();
    bitmap.put_pixel(2, 3, image::Rgba([0, 0, 0, 100]));
    bitmap.put_pixel(8, 4, image::Rgba([4, 0, 0, 0]));
    bitmap.save(b).unwrap();
    let report = canto(&["compare", a, b, "--diff", diff], false);
    assert_eq!(report["bounds"], serde_json::json!([2, 3, 7, 2]));
    assert_eq!(report["changed"], 2);
    assert_eq!(
        image::open(diff).unwrap().into_rgba8().get_pixel(2, 3)[3],
        255
    );
    let check = canto(
        &["compare", a, b, "--tolerance", "4", "--max-changed", "1"],
        true,
    );
    assert_eq!(check["changed"], 1);
    assert_eq!(check["maxDelta"], 100);
    assert_eq!(canto(&["compare", a, a], true)["bounds"], Value::Null);
    fs::remove_dir_all(dir).unwrap();
}
