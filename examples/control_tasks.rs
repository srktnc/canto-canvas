use canto_canvas::widgets::*;
use std::{hint::black_box, time::Instant};
fn sample(name: &str, mut f: impl FnMut()) {
    let mut times = Vec::with_capacity(200);
    for i in 0..220 {
        let t = Instant::now();
        f();
        if i >= 20 {
            times.push(t.elapsed().as_nanos());
        }
    }
    times.sort_unstable();
    println!("{name},{},{}", times[99], times[189]);
}
fn main() {
    println!("task,p50_ns,p95_ns");
    sample("focus", || {
        assert_eq!(
            behavior::next_enabled(1000, None, false, |i| i == black_box(900)),
            Some(900)
        )
    });
    let sheet = canto_canvas::shadcn::stylesheet("");
    sample("tabs", || {
        let mut u=canto_canvas::ui::Ui::parse(r#"<Window><Row class="tabs" role="tablist"><Button class="tab" role="tab" aria-selected="true" id="a">One</Button></Row><Box class="separator"/><Text class="badge success">Saved</Text><Text class="alert error">Error</Text></Window>"#,&sheet).unwrap();
        u.try_layout(360., 260.).unwrap();
        assert_eq!(u.get("a").unwrap().bounds.h, 28.);
    });
    let dock = DockLayout::new(120);
    sample("dock_preview", || {
        black_box(
            dock.preview_drop(3, 9, Placement::Split(Dock::Left, 0.3), |_, _, _| true)
                .unwrap(),
        );
    });
    let mut table = data::Table::new(
        &["Item"],
        (0..10000).map(|row| (row, vec![row.to_string()])).collect(),
        24.,
    )
    .unwrap();
    let mut tick = false;
    sample("grid_batch", || {
        tick = !tick;
        let edits: Vec<_> = (0..100)
            .map(|row| {
                (
                    data::Cell { row, column: 0 },
                    if tick { "one" } else { "two" },
                )
            })
            .collect();
        assert_eq!(table.edit_batch(&edits).unwrap(), 100);
    });
    let mut tree = data::Tree::new(
        (0..10000)
            .map(|id| data::Item {
                id,
                label: id.to_string(),
                branch: false,
            })
            .collect(),
        24.,
    )
    .unwrap();
    let mut id = 0;
    sample("tree_reveal", || {
        id = (id + 137) % 10000;
        assert!(tree.reveal_path(id));
    });
    use canto_canvas::ui::text::{Paragraph, RichEditor, SpanStyle};
    let mut p = Paragraph::new();
    p.push_text("Hello World", SpanStyle::default());
    let mut rich = RichEditor::new(p, 10).unwrap();
    sample("rich_batch", || {
        assert!(
            rich.replace_many(&[(0..1, Paragraph::new()), (6..7, Paragraph::new())])
                .unwrap()
        );
        assert!(rich.undo());
    });
    let mut doc = canto_canvas::editor::Document::new(&"    let a = 1;\n".repeat(100), true);
    doc.select_all();
    sample("comment_lines", || assert!(doc.toggle_line_comment("//")));
    let mut graph = graph::Graph::default();
    for i in 1..=3 {
        graph.nodes.insert(
            i,
            graph::Node {
                title: String::new(),
                at: [0.; 2],
            },
        );
    }
    sample("wire_insert", || {
        assert!(graph.connect(1, 2));
        assert!(graph.insert_on_wire(2, 3));
        graph.disconnect(3);
    });
    let objects = vec![1; 1000];
    let selection: Vec<_> = (0..objects.len()).collect();
    sample("inspector", || {
        assert!(
            PropertyValue::consensus(black_box(&objects), &selection, |v| PropertyValue::Integer(
                *v
            ))
            .unwrap()
            .is_some()
        );
    });
    let mut track = canto_canvas::choreography::Timeline::default();
    for i in 0..1000 {
        track.key(i as f32 / 24., 0., "linear").unwrap();
    }
    sample("frame_grid", || {
        black_box(track.clone().quantize(60.).unwrap());
    });
    use canto_canvas::Rect;
    let mut floats = DockLayout::new(40);
    let workspace = Rect::new(0., 0., 900., 600.);
    assert!(floats.float(1, workspace));
    sample("float_resize", || {
        tick = !tick;
        assert!(floats.constrain_float(
            1,
            Rect::new(if tick { 12. } else { 900. }, 0., 300., 200.),
            workspace,
            [32.; 2]
        ));
    });
    let windows = DockWindows::new(50);
    sample("transfer_group", || {
        let mut next = windows.clone();
        assert!(next.transfer_group(0, 1, &[3, 4, 5, 6], None));
        black_box(next);
    });
    let mut keys: Vec<String> = (0..50).map(|i| format!("panel_{i}")).collect();
    let saved = windows.save_named(&keys).unwrap();
    keys.reverse();
    sample("restore_workspace", || {
        black_box(DockWindows::load_named(&saved, &keys).unwrap());
    });
    let mut shortcuts = Shortcuts::default();
    shortcuts.register("", "Ctrl+S", "save").unwrap();
    shortcuts
        .register("editor", "Ctrl+S", "save_source")
        .unwrap();
    sample("shortcut", || {
        assert_eq!(
            shortcuts.resolve(&["pane", "editor"], "ctrl+s"),
            Some("save_source")
        )
    });
    let mut history = canto_canvas::application::History::new(vec![0u32; 1000], 16);
    sample("transaction", || {
        assert!(
            history
                .transaction(|v| {
                    for n in v {
                        *n += 1;
                    }
                    Ok::<_, ()>(())
                })
                .unwrap()
        );
        assert!(history.undo());
    });
    let mut level = 1.;
    let mut property = Property {
        id: 1,
        label: "Level",
        field: Field::Scalar(&mut level, 0.0..=1.),
    };
    sample("preset", || {
        tick = !tick;
        black_box(
            property
                .set_value(PropertyValue::Scalar(if tick { 1. } else { 0. }))
                .unwrap(),
        );
    });
    let mut big = graph::Graph::default();
    for id in 0..50000 {
        big.nodes.insert(
            id,
            graph::Node {
                title: String::new(),
                at: [(id % 100) as f32 * 180., (id / 100) as f32 * 100.],
            },
        );
    }
    let index = big.index();
    let mut selected = 0;
    sample("indexed_pick_50k", || {
        selected = (selected + 117) % 50000;
        let point = [
            (selected % 100) as f32 * 180. + 5.,
            (selected / 100) as f32 * 100. + 5.,
        ];
        assert_eq!(index.node_at(point, [0., 0.]), Some(selected));
    });
    let mut tracks = TrackEditor {
        time: 0.5,
        ..Default::default()
    };
    for id in 0..16 {
        let mut t = canto_canvas::choreography::Timeline::default();
        t.key(0., 0.5, "linear").unwrap();
        let mut c = CurveEditor::new(t, Rect::new(0., 0., 2., 1.));
        c.selected = Some(0);
        tracks.channels.push((id, c));
    }
    sample("duplicate_keys", || {
        assert_eq!(tracks.duplicate_at_playhead("linear").unwrap(), 16);
        for (_, c) in &mut tracks.channels {
            assert!(c.track.remove(1));
            c.selected = Some(0);
        }
    });
    use canto_canvas::runtime::{Context, Plugin};
    let plugins = [
        Plugin {
            id: "app",
            requires: &["layout"],
            install: |_| {},
        },
        Plugin {
            id: "layout",
            requires: &["tokens"],
            install: |_| {},
        },
        Plugin {
            id: "tokens",
            requires: &[],
            install: |_| {},
        },
    ];
    sample("plugin_plan", || {
        let mut ctx = Context::default();
        ctx.install_plugins(&plugins).unwrap();
        assert!(ctx.has_plugin("app"));
    });
    // Replay a typical workspace change while the large graph, grid and tree
    // remain resident. Full persistence and restore are part of the sample.
    let mut sequence = 0u64;
    sample("mixed_workspace", || {
        sequence += 1;
        let id = (sequence * 127) % 10000;
        assert!(tree.reveal_path(id));
        assert!(table.edit(
            data::Cell { row: id, column: 0 },
            &format!("revision {sequence}")
        ));
        let mut w = windows.clone();
        assert!(w.transfer_group(0, 3, &[4, 7, 19], None));
        let json = w.save_named(&keys).unwrap();
        let restored = DockWindows::load_named(&json, &keys).unwrap();
        assert_eq!(restored, w);
        let mut workspace_history = canto_canvas::application::History::new(restored, 8);
        assert!(
            workspace_history
                .transaction(|w| if w.merge(3, 0, Dock::Left, 0.2) {
                    Ok(())
                } else {
                    Err("merge")
                })
                .unwrap()
        );
        assert!(workspace_history.undo());
        assert_eq!(workspace_history.current(), &w);
        let point = [(id % 100) as f32 * 180. + 5., (id / 100) as f32 * 100. + 5.];
        assert_eq!(index.node_at(point, [0., 0.]), Some(id));
    });
}
