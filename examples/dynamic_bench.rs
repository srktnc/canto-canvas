//! Time live edits, editor frame encoding, and localized changes to nested UI.
use canto_canvas::{
    editor::{Document, Editor, rust_syntax},
    paint::Canvas,
    ui::Ui,
    window::Gpu,
};
use std::{hint::black_box, time::Instant};

fn sample(case: &str, count: usize, mut step: impl FnMut(usize), mut fence: impl FnMut()) {
    let mut cpu = Vec::with_capacity(count);
    let mut total = Vec::with_capacity(count);
    for i in 0..count + 32 {
        let start = Instant::now();
        step(i);
        let encode = start.elapsed();
        fence();
        let elapsed = start.elapsed();
        if i >= 32 {
            cpu.push(encode.as_nanos());
            total.push(elapsed.as_nanos());
        }
    }
    cpu.sort_unstable();
    total.sort_unstable();
    println!(
        "{case},{},{},{}",
        cpu[count / 2 - 1],
        total[count / 2 - 1],
        total[count * 95 / 100 - 1]
    );
}
fn main() {
    println!("case,cpu_ns,total_ns,p95_ns");
    let source = "let title = \"İstanbul\"; // editor\n".repeat(10000);
    for (case, pos) in [("tail", source.len()), ("middle", source.len() / 2)] {
        let mut doc = Document::new(&source, true);
        doc.move_to(pos, false);
        for _ in 0..160 {
            doc.insert("a");
            doc.delete(false);
        }
        sample(
            case,
            600,
            |_| {
                doc.insert(black_box("ş"));
                doc.delete(false);
                black_box(doc.caret());
            },
            || {},
        );
        assert_eq!(doc.text(), source);
    }
    let mut xml = String::from("<Root>");
    for n in 0..80 {
        xml.push_str("<Section>");
        for j in 0..16 {
            xml.push_str(&format!(
                "<Row><Box id='b{n}_{j}'/><Text id='t{n}_{j}'>Item</Text></Row>"
            ));
        }
        xml.push_str("</Section>");
    }
    xml.push_str("</Root>");
    let mut ui=Ui::parse(&xml,"Root,Section{display:flex;flex-direction:column}Section{height:320px}Row{display:flex;height:20px}Box{width:14px;height:14px;background:#aabbcc}.on{background:red}Text{width:140px;height:20px}").unwrap();
    ui.try_layout(1200., 25600.).unwrap();
    assert_eq!(ui.elements().len(), 3921);
    sample(
        "paint_class",
        240,
        |i| {
            assert!(ui.set_class("b40_8", if i % 2 == 0 { "on" } else { "" }));
            ui.try_layout(1200., 25600.).unwrap();
            black_box(ui.get("b40_8").unwrap());
        },
        || {},
    );
    sample(
        "change_text",
        240,
        |i| {
            assert!(ui.set_text("t40_8", if i % 2 == 0 { "Item 1" } else { "Item 2" }));
            ui.try_layout(1200., 25600.).unwrap();
            black_box(ui.get("t40_8").unwrap());
        },
        || {},
    );
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = canto_canvas::shader::viewport(&gpu, &mut c, "editor", 960, 720).unwrap();
    let mut editor = Editor::new(&source, true);
    editor.highlight = Some(rust_syntax);
    editor.document.move_to(12, false);
    sample(
        "editor_frame",
        120,
        |i| {
            if i % 2 == 0 {
                editor.document.insert("ü")
            } else {
                editor.document.delete(false)
            }
            c.frame(&gpu, &target, 1., |c, r| editor.draw(c, r));
        },
        || {
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
        },
    );
    assert_eq!(editor.document.text(), source);
}
