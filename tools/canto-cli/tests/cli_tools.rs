use serde_json::Value;
use std::{fs, process::Command};

// Fixture paths in CLI invocations are relative to the workspace root.
fn canto_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_canto"));
    command.current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    command
}

fn canto(args: &[&str], success: bool) -> Value {
    let output = canto_command().args(args).output().unwrap();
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
        !canto_command()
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
        "tools/canto-cli/src/templates/app.ui",
        "tools/canto-cli/src/templates/style.css",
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
        !canto_command()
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

#[test]
fn local_components_are_pinned_and_never_overwritten() {
    let dir = std::env::temp_dir().join(format!("canto-registry-{}", std::process::id()));
    let out = dir.join("vendor");
    let registry = dir.to_str().unwrap();
    let package = "mixer@1.2.0";
    let add = [
        "registry",
        "add",
        registry,
        package,
        "recipes/mixer/view.ui",
        "recipes/mixer/view.css",
    ];
    canto(&add, true);
    assert_eq!(canto(&["registry", "list", registry], true)[0], package);
    let install = [
        "registry",
        "install",
        registry,
        package,
        out.to_str().unwrap(),
    ];
    canto(&install, true);
    assert_eq!(
        fs::read_to_string(out.join("canto.lock")).unwrap().trim(),
        package
    );
    assert_eq!(
        fs::read(out.join("view.ui")).unwrap(),
        include_bytes!("../../../recipes/mixer/view.ui")
    );
    for a in [
        &add[..],
        &install[..],
        &["registry", "install", registry, "../x@1.0.0", registry],
    ] {
        assert!(!canto_command().args(a).output().unwrap().status.success());
    }
    let result = canto(
        &[
            "interact",
            out.join("view.ui").to_str().unwrap(),
            out.join("view.css").to_str().unwrap(),
            "recipes/mixer/steps.json",
            "--props",
            "recipes/mixer/view.props.json",
        ],
        true,
    );
    assert_eq!(result["props"]["gain"], 0.75);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires a GPU"]
fn fixed_rate_animation_uses_props_timing_and_fresh_output() {
    use image::AnimationDecoder;
    let dir = std::env::temp_dir().join(format!("canto-animation-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dest = dir.join("motion.png");
    let args = [
        "animate",
        "examples/export/view.ui",
        "examples/export/view.css",
        dest.to_str().unwrap(),
        "--size",
        "640x360",
        "--fps",
        "4",
        "--frames",
        "8",
        "--props",
        "examples/export/view.props.json",
    ];
    let report = canto(&args, true);
    assert_eq!(report["frames"], 8);
    let original = fs::read(&dest).unwrap();
    let frames = image::codecs::png::PngDecoder::new(std::io::Cursor::new(&original))
        .unwrap()
        .apng()
        .unwrap()
        .into_frames()
        .collect_frames()
        .unwrap();
    assert_eq!(frames.len(), 8);
    for f in &frames {
        let (num, den) = f.delay().numer_denom_ms();
        assert_eq!(num, 250 * den);
        assert_eq!(f.buffer().dimensions(), (640, 360));
    }
    let rail = |i: usize, x| frames[i].buffer().get_pixel(x, 215).0;
    assert!(rail(0, 92)[1] > 180);
    assert!(rail(4, 548)[0] > 180);
    assert_eq!(rail(0, 548), rail(4, 92));
    assert_eq!(frames[2].buffer(), frames[6].buffer());
    assert!(
        !canto_command()
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(fs::read(&dest).unwrap(), original);
    fs::remove_dir_all(dir).unwrap();
}
