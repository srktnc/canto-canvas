use canto_canvas::ui::{Pointer, Ui};

fn sample(text: &str, props: &str) -> Ui {
    let mut ui = Ui::parse(
        &format!("<Box><Text>{text}</Text></Box>"),
        &format!("Text{{font-size:16px;line-height:20px;{props}}}"),
    )
    .unwrap();
    ui.try_layout(320., 200.).unwrap();
    ui
}

#[test]
fn clamp_and_last_alignment_affect_layout_and_hit_testing() {
    let mut ui = sample("alpha\nbeta\ngamma", "line-clamp:2;text-align-last:right;");
    assert_eq!(ui.elements()[1].bounds.h, 40.);
    ui.pointer(0., 30., Pointer::Down);
    ui.pointer(315., 30., Pointer::Up);
    assert_eq!(ui.selected_text(), Some("beta"));
    let ui = sample(
        "abcdefghij",
        "width:16px;height:auto;word-break:break-all;max-lines:3;",
    );
    assert_eq!(ui.elements()[1].bounds.h, 60.);
}

#[test]
fn transformed_display_maps_selection_to_original_utf8() {
    let text = "Straße\tπ e\u{301}";
    let mut ui = sample(
        text,
        "text-transform:uppercase;tab-size:4;text-indent:18px;",
    );
    ui.pointer(0., 10., Pointer::Down);
    ui.pointer(319., 10., Pointer::Up);
    assert_eq!(ui.selected_text(), Some(text));
    assert_eq!(ui.elements()[1].text, text);
    let mut rtl = sample("אבג", "text-transform:uppercase;text-align-last:right;");
    rtl.pointer(319., 10., Pointer::Down);
    rtl.pointer(1., 10., Pointer::Up);
    assert_eq!(rtl.selected_text(), Some("אבג"));
}

#[test]
fn rejects_invalid_text_metrics() {
    for prop in [
        "font-width:0%",
        "word-break:nonsense",
        "line-clamp:0",
        "max-lines:-1",
        "text-decoration-thickness:-1px",
        "tab-size:65",
        "text-align-last:sideways",
    ] {
        assert!(
            Ui::parse("<Text/>", &format!("Text{{{prop}}}")).is_err(),
            "{prop}"
        );
    }
}

#[test]
#[ignore = "requires a GPU"]
fn underlines_and_transforms_reach_gpu() {
    use canto_canvas::{
        paint::Canvas,
        window::{Gpu, Scene},
    };
    struct Test(Canvas, Ui);
    impl Scene for Test {
        fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
            self.0
                .frame(gpu, target, scale, |c, _| self.1.draw(c, |_, _| {}));
        }
    }
    let path = std::env::temp_dir().join(format!("canto-underline-{}.png", std::process::id()));
    let ui = sample(
        "Straße",
        "text-transform:uppercase;text-indent:12px;text-decoration-line:underline;text-decoration-color:red;text-decoration-thickness:2px;text-decoration-style:wavy;text-underline-offset:2px;text-underline-position:under;",
    );
    canto_canvas::snapshot(&path, 320, 200, 1., |gpu| Test(Canvas::new(gpu), ui)).unwrap();
    let data = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(data))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut buf).unwrap();
    let underline = buf
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 140 && p[1] < 50 && p[2] < 50)
        .count();
    assert!(
        underline > 50,
        "expected visible red underline, got {underline} pixels"
    );
}

#[test]
fn sideways_lines_and_logical_alignment_preserve_selection() {
    for (mode, x, y1, y2) in [
        ("sideways-rl", 30., 1., 119.),
        ("sideways-lr", 10., 119., 1.),
    ] {
        let mut ui = sample(
            "one\ntwo",
            &format!("writing-mode:{mode};width:max-content;height:120px"),
        );
        assert_eq!(ui.elements()[1].bounds.w, 40.);
        ui.pointer(x, y1, Pointer::Down);
        ui.pointer(x, y2, Pointer::Up);
        assert_eq!(ui.selected_text(), Some("one"));
    }
    let mut ui = sample("word", "text-align:start;direction:rtl");
    ui.pointer(250., 10., Pointer::Down);
    ui.pointer(319., 10., Pointer::Up);
    assert_eq!(ui.selected_text(), Some("word"));
}
