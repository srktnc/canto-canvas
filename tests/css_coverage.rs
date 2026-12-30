//! One accepted declaration per property, through the public API.
//! This smoke catalog measures names accepted through layout, not CSS conformance or pixels.
use canto_canvas::ui::Ui;
use std::collections::BTreeSet;

const STANDARD: &[(&str, &str)] = &[
    (
        "projection and path anchoring",
        "perspective:600px; perspective-origin:right bottom;
         color-interpolation-filters:sRGB;view-transition-name:hero;view-transition-class:card;
         transform-style:preserve-3d; backface-visibility:hidden; offset-anchor:center;",
    ),
    (
        "table",
        "table-layout:fixed; border-spacing:4px 8px; border-collapse:collapse;",
    ),
    (
        "multi-column flow",
        "columns:12em 3; column-count:2; column-width:120px;
         column-fill:balance; column-span:all; break-before:column; break-after:avoid-column;",
    ),
    (
        "containers and floats",
        "container: card / size; container-name: card; container-type:inline-size;
         contain-intrinsic-size: 200px 90px; contain-intrinsic-width:210px;
         contain-intrinsic-height:75px; contain-intrinsic-inline-size:240px;
         contain-intrinsic-block-size:90px; float:right; clear:both; scrollbar-width: thin;",
    ),
    (
        "box",
        "
        color-scheme: light dark; box-sizing: border-box; direction: ltr; position: relative; z-index: 2;
        inset: 4px auto; top: 6px; right: auto; bottom: auto; left: 1%;
        width: 70%; height: auto; min-width: 120px; max-width: 40rem;
        min-height: 5rem; max-height: 60vh; aspect-ratio: 16 / 9;
        margin: 4px auto; margin-top: 1em; margin-right: 6px;
        margin-bottom: 8px; margin-left: 2%;
        padding: 8px 12px; padding-top: 10px; padding-right: 14px;
        padding-bottom: 8px; padding-left: 12px;
        overflow: hidden; overflow-x: clip; overflow-y: auto;
    ",
    ),
    (
        "logical edges",
        "
        padding-inline: 2px 4px; padding-inline-start: 1px; padding-inline-end: 4px;
        padding-block: 6px 7px; padding-block-start: 6px; padding-block-end: 7px;
        margin-inline: -2px auto; margin-inline-start: 10px; margin-inline-end: 2px;
        margin-block: 5px; margin-block-start: 5px; margin-block-end: 10px;
        inset-inline: auto; inset-inline-start: 10%; inset-inline-end: auto;
        inset-block: 0 auto; inset-block-start: 1px; inset-block-end: auto;
    ",
    ),
    (
        "flex & alignment",
        "
        flex: 1 0 120px; flex-grow: 2; flex-shrink: 1; flex-basis: 25%;
        flex-flow: row wrap; flex-direction: column; flex-wrap: nowrap;
        gap: 4px 8px; row-gap: 4px; column-gap: 8px;
        place-items: center; align-items: stretch; justify-items: start;
        place-content: center; align-content: space-around; justify-content: space-between;
        place-self: center; align-self: end; justify-self: start;
    ",
    ),
    (
        "grid",
        r#"
        display: grid;
        grid-template-areas: "title title" "rail body";
        grid-template-columns: repeat(2, minmax(0, 1fr));
        grid-template-rows: 32px auto; grid-auto-flow: row dense;
        grid-auto-columns: 80px; grid-auto-rows: minmax(24px, auto);
        grid-area: body; grid-row: 2 / 3; grid-column: 1 / span 2;
        grid-row-start: 2; grid-row-end: 3; grid-column-start: 1; grid-column-end: 3;
    "#,
    ),
    (
        "borders",
        "
        border: 1px solid #aaaaee;
        border-color: #ccaaff; border-style: solid; border-width: 1px 2px;
        border-top: 2px solid #cceeff; border-top-width: 2px;
        border-top-color: #ddbbee; border-top-style: dotted;
        border-right: 1px solid #ddaaff; border-right-width: 1px;
        border-right-color: #ddccff; border-right-style: dashed;
        border-bottom: 3px double #ccbbff; border-bottom-width: 3px;
        border-bottom-color: #8888ee; border-bottom-style: double;
        border-left: 2px solid #bb99ee; border-left-width: 2px;
        border-left-color: #eeeedd; border-left-style: solid;
        border-radius: 12px 8px; border-top-left-radius: 12px; border-top-right-radius: 8px;
        border-bottom-left-radius: 6px; border-bottom-right-radius: 10px;
    ",
    ),
    (
        "paint & images",
        "
        background: #111120; background-color: rgb(16 16 32);
        background-image: linear-gradient(135deg, #4433ff, #cc88ff);
        background-position: center bottom; background-size: cover;
        object-position: 50% 25%; object-fit: contain;
        box-shadow: 0 4px 18px #00000044; text-shadow: 0 2px 4px #00000080;
    ",
    ),
    (
        "effects",
        "
        filter: contrast(1.1) saturate(120%); backdrop-filter: blur(8px);
        clip-path: inset(0 round 8px); mix-blend-mode: screen; isolation: isolate;
        mask: url('soft'); mask-image: url('shape'), url('soft'); mask-mode: alpha; mask-composite:intersect;
    ",
    ),
    (
        "scrolling",
        "
        scroll-behavior: smooth; scroll-snap-type: y mandatory; scroll-snap-align: center; scroll-snap-stop: always;
        scroll-margin: 8px 10px;
        scroll-margin-top: 4px; scroll-margin-right: 4px; scroll-margin-bottom: 4px; scroll-margin-left: 4px;
        scroll-margin-inline: 4px; scroll-margin-inline-start: 4px; scroll-margin-inline-end: 4px;
        scroll-margin-block: 4px; scroll-margin-block-start: 4px; scroll-margin-block-end: 4px;
        scroll-padding: 8px 10px;
        scroll-padding-top: 4px; scroll-padding-right: 4px; scroll-padding-bottom: 4px; scroll-padding-left: 4px;
        scroll-padding-inline: 4px; scroll-padding-inline-start: 4px; scroll-padding-inline-end: 4px;
        scroll-padding-block: 4px; scroll-padding-block-start: 4px; scroll-padding-block-end: 4px;
    ",
    ),
    (
        "logical dimensions and borders",
        "
        overflow-inline: hidden; overflow-block: auto;
        grid-gap: 8px; grid-row-gap: 4px; grid-column-gap: 5px;
        text-wrap: wrap; text-wrap-mode: nowrap; word-wrap: break-word;
        clip: rect(0px, 30px, 30px, 0px); clip-rule: evenodd; background-blend-mode: screen;
        inline-size: 220px; block-size: 120px; min-inline-size: 80px; max-inline-size: 45vw;
        min-block-size: 60px; max-block-size: 40vh;
        border-inline: 2px solid red; border-inline-width: 2px;
        border-inline-style: dashed; border-inline-color: blue;
        border-inline-start: 2px solid red; border-inline-start-width: 2px;
        border-inline-start-style: dashed; border-inline-start-color: blue;
        border-inline-end: 2px solid red; border-inline-end-width: 2px;
        border-inline-end-style: dashed; border-inline-end-color: blue;
        border-block: 2px solid red; border-block-width: 2px;
        border-block-style: dashed; border-block-color: blue;
        border-block-start: 2px solid red; border-block-start-width: 2px;
        border-block-start-style: dashed; border-block-start-color: blue;
        border-block-end: 2px solid red; border-block-end-width: 2px;
        border-block-end-style: dashed; border-block-end-color: blue;
        border-start-start-radius:5px; border-start-end-radius:6px;
        border-end-start-radius:8px; border-end-end-radius:10px;
    ",
    ),
    (
        "decorations and grid shorthands",
        "
        background-origin: padding-box; background-clip: padding-box;
        mask-origin: border-box; mask-clip: padding-box; mask-position:center; mask-size:80% 80%;
        background-position-x: 20%; background-position-y: center; background-repeat: repeat-x;
        outline: 2px solid orange; outline-style: dotted; outline-width: 3px;
        outline-color: blue; outline-offset: 4px;
        grid: auto auto / 1fr 1fr; grid-template: 40px 20px / 60px 1fr;
    ",
    ),
    ("interaction and order","
       order: -1; cursor: crosshair; accent-color:#56aaff; visibility:visible; pointer-events:auto;
       overscroll-behavior: auto contain; overscroll-behavior-x:none; overscroll-behavior-y:auto;
       overscroll-behavior-block:contain; overscroll-behavior-inline:auto;
    "),
    (
       "vector primitives",
       r#"
       cx: 50%; cy: 20px; r: 16px; rx: 20%; ry: 10%; x: 2px; y: 1px;
       d: path("M0 0 L12 4 L24 0 Z");
       fill: olive; fill-rule: evenodd; fill-opacity: 80%;
       stroke: red; stroke-width: 2px; stroke-linecap: round; stroke-linejoin: bevel;
       stroke-miterlimit: 4; stroke-opacity: 0.5; stroke-dasharray: 3px 4px; stroke-dashoffset: 3px;
       vector-effect: non-scaling-stroke; paint-order: stroke fill; shape-rendering: geometricPrecision;
       "#,
    ),
    (
        "image borders and point markers",
        "
        border-image: url('frame') 8 fill / 12px / 2px round;
        border-image-source: url('frame'); border-image-slice: 16 20% fill;
        border-image-width: 10px 4px; border-image-outset: 3px;
        border-image-repeat: repeat stretch;
        marker: url('dot'); marker-start:url('start'); marker-mid:url('dot'); marker-end:url('end');
    ",
    ),
    (
       "resets and containment",
       "all: initial; contain: layout paint; offset: path('M0 0 L40 10') 20% auto; offset-position: 10px 4px;",
    ),
    ("text decoration, wrapping and font axes", "text-decoration-color: #8b7aff; text-decoration-style: wavy; text-decoration-thickness: 2px;
        text-underline-offset: 3px; text-underline-position: under; font-width: 90%;
        font-stretch: condensed; font-optical-sizing: auto; text-align-last: center;
        line-clamp: 2; max-lines: 3; word-break: break-all; text-indent: 8px;
        text-transform: uppercase; tab-size: 4;"),
    (
        "typography",
        r#"
        font: bold 16px/1.2 Inter;
        font-family: "Inter", sans-serif; font-size: 16px; font-weight: 540;
        font-style: italic; font-variation-settings: "wght" 600;
        color: hsl(250 70% 60%); text-align: center; line-height: 1.3; writing-mode:sideways-rl;
        letter-spacing: 0.4px; white-space: nowrap; overflow-wrap: anywhere;
        text-overflow: ellipsis; user-select: text;
        text-decoration: underline; text-decoration-line: line-through;
    "#,
    ),
    (
        "motion",
        r#"
        transform: translateY(-3px) rotate(5deg); transform-origin: center center;
        opacity: 0.85; transition: opacity 200ms ease-out;
        transition-delay: 100ms; transition-duration: 0.5s;
        transition-property: opacity; transition-timing-function: ease-in-out;
        translate: 2px 5px; rotate: 15deg; scale: 0.8 1.2;
        offset-rotate: auto 10deg;
        offset-path: path("M 0 0 L 50 20"); offset-distance: 35%;
        animation: pulse 2s linear; animation-name: pulse; animation-duration: 900ms; animation-delay: 100ms;
        animation-iteration-count: 3; animation-direction: alternate;
        animation-timing-function: ease-in-out; animation-fill-mode: forwards;
        animation-range: 10% 90%; animation-range-start: 15%; animation-range-end: 80%;
        animation-play-state: running; animation-composition:replace; animation-timeline: scroll();
    "#,
    ),
];

// CSS Borders Level 4 draft, separate from the established property catalog.
const DRAFT: &[(&str, &str)] = &[(
    "corner shorthands",
    "
        corner: 10px squircle;
        corner-shape: round bevel notch scoop;
        corner-top-left: 12px bevel;
        corner-top-left-shape: superellipse(1.5);
        corner-top-right: 12px bevel;
        corner-top-right-shape: superellipse(1.5);
        corner-bottom-left: 12px bevel;
        corner-bottom-left-shape: superellipse(1.5);
        corner-bottom-right: 12px bevel;
        corner-bottom-right-shape: superellipse(1.5);
        corner-start-start: 12px bevel;
        corner-start-start-shape: superellipse(1.5);
        corner-start-end: 12px bevel;
        corner-start-end-shape: superellipse(1.5);
        corner-end-start: 12px bevel;
        corner-end-start-shape: superellipse(1.5);
        corner-end-end: 12px bevel;
        corner-end-end-shape: superellipse(1.5);
        corner-top: 10px 15px round squircle;
        corner-top-shape: round bevel;
        border-top-radius: 12px 8px;
        corner-left: 10px 15px round squircle;
        corner-left-shape: round bevel;
        border-left-radius: 12px 8px;
        corner-bottom: 10px 15px round squircle;
        corner-bottom-shape: round bevel;
        border-bottom-radius: 12px 8px;
        corner-right: 10px 15px round squircle;
        corner-right-shape: round bevel;
        border-right-radius: 12px 8px;
        corner-block-start: 10px 15px round squircle;
        corner-block-start-shape: round bevel;
        border-block-start-radius: 12px 8px;
        corner-block-end: 10px 15px round squircle;
        corner-block-end-shape: round bevel;
        border-block-end-radius: 12px 8px;
        corner-inline-start: 10px 15px round squircle;
        corner-inline-start-shape: round bevel;
        border-inline-start-radius: 12px 8px;
        corner-inline-end: 10px 15px round squircle;
        corner-inline-end-shape: round bevel;
        border-inline-end-radius: 12px 8px;
    ",
)];

const EXTENSIONS: &[(&str, &str)] = &[("Canto motion", "layout-transition: 220ms ease-out;")];

fn check(groups: &[(&str, &str)]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for &(category, declarations) in groups {
        let css = format!(
            "@keyframes pulse {{ from {{ opacity: 0.2 }} to {{ opacity: 1 }} }} #sample {{ {declarations} }}"
        );
        let mut ui = Ui::parse(
            "<Window><Box id='sample'><Text>Canvas</Text></Box></Window>",
            &css,
        )
        .unwrap_or_else(|e| panic!("{category} parse: {e}"));
        ui.try_layout(960., 640.)
            .unwrap_or_else(|e| panic!("{category} layout: {e}"));
        for item in declarations
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let (key, _) = item.split_once(':').unwrap();
            assert!(
                ui.computed(1).contains_key(key),
                "{category}: missing {key}"
            );
            assert!(names.insert(key.to_owned()), "duplicate property {key}");
        }
    }
    names
}

#[test]
fn property_smoke_catalog() {
    let standard = check(STANDARD);
    let draft = check(DRAFT);
    let extensions = check(EXTENSIONS);
    assert!(draft.is_disjoint(&standard) && draft.is_disjoint(&extensions));
    assert!(standard.is_disjoint(&extensions));
    let completions = canto_canvas::compiler::schema::properties()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        completions,
        standard
            .union(&extensions)
            .chain(draft.iter())
            .cloned()
            .chain(["content".into()])
            .collect()
    );
    println!(
        "Standard CSS names = {}, draft names = {}, Canto extensions = {}",
        standard.len(),
        draft.len(),
        extensions.len()
    );
    assert_eq!(
        (standard.len(), draft.len(), extensions.len()),
        (346, 42, 1)
    );
}

#[test]
fn logical_edges_follow_inherited_direction_and_source_order() {
    for (dir, expected) in [("ltr", 18.), ("rtl", 7.)] {
        let css = format!(
            "Window {{direction:{dir}}} Row {{padding-inline:3px 7px; padding-inline-start:18px; padding-block:4px 6px;}} Text {{height:20px}}"
        );
        let mut ui = Ui::parse("<Window><Row><Text/></Row></Window>", &css).unwrap();
        ui.try_layout(200., 100.).unwrap();
        let r = ui.elements()[2].bounds;
        assert_eq!((r.x, r.y, r.w, r.h), (expected, 4., 175., 20.));
    }
}

#[test]
fn generated_labels_preserve_structural_sibling_matching() {
    let mut ui = Ui::parse(
        "<Window><Row count='7'>Inbox</Row></Window>",
        r#"
        Row {flex-direction:row}
        Row::before {content:'→ ';color:orange}
        Row::after {content:'(' attr(count) ')'}
        Row:only-child {height:28px}"#,
    )
    .unwrap();
    ui.try_layout(300., 120.).unwrap();
    assert_eq!(ui.elements()[1].bounds.h, 28.);
    assert_eq!(ui.elements()[2].text, "→ ");
    assert_eq!(ui.elements()[3].text, "Inbox");
    assert_eq!(ui.elements()[4].text, "(7)");
}

#[test]
fn hit_order_and_hidden_nodes() {
    let mut ui=Ui::parse("<Box><Button id='a'/><Button id='b'/><Button id='c'/></Box>",
        "Button {height:30px} #c{order:-1;cursor:crosshair} #a{pointer-events:none} #b{visibility:hidden}").unwrap();
    ui.try_layout(200., 120.).unwrap();
    assert_eq!(ui.get("c").unwrap().bounds.y, 0.);
    assert_eq!(ui.cursor_at(10., 15.), winit::window::CursorIcon::Crosshair);
    assert_eq!(ui.inspect_at(10., 45.), Some(0));
    assert_eq!(ui.inspect_at(10., 75.), Some(0));
}

#[test]
fn initial_resets_width_and_paint_contains_hit_testing() {
    let mut ui = Ui::parse(
        "<Root><Pane><Button id='outside'/></Pane></Root>",
        "
        Root{--w:50px;direction:rtl}
        Pane{width:200px;all:initial;width:var(--w);height:36px;contain:paint}
        Button{position:absolute;right:60px;top:5px;width:20px;height:20px}
    ",
    )
    .unwrap();
    ui.try_layout(300., 120.).unwrap();
    let r = ui.elements()[1].bounds;
    assert_eq!(r.w, 50.);
    assert_eq!(r.x, 250.);
    let b = ui.get("outside").unwrap().bounds;
    assert!(b.x < r.x);
    assert_eq!(ui.inspect_at(b.center().0, b.center().1), Some(0));
}

#[test]
fn named_container_uses_eligible_ancestor_and_preserves_parent_math() {
    let mut ui = Ui::parse(
        "<Root><Card><Cell><Item/></Cell></Card></Root>",
        "
      Card { container: profile / size; width: 50%; height: 160px }
      Cell { container-type: inline-size; width:100px; height: 60px }
      Item { width: calc(50% + 10cqw); height:10cqh }
      @container profile (width >= 300px) { Item { width: 80px } }
      @container missing (width > 0px) { Item { width: 99px } }
      @container (height > 100px) { Item { margin-top: 5px } }
    ",
    )
    .unwrap();
    for (viewport, width) in [(400., 60.), (800., 80.)] {
        ui.try_layout(viewport, 300.).unwrap();
        let b = ui.elements()[3].bounds;
        assert_eq!((b.w, b.h, b.y), (width, 16., 5.));
    }
}

#[test]
fn contained_auto_dimensions_ignore_oversized_children_and_floats_clear() {
    let mut ui = Ui::parse(
        "<Root><A><Large/></A><B/><C/></Root>",
        "
        Root {display:block}
        A {contain:strict; contain-intrinsic-size:80px 60px; contain-intrinsic-inline-size:100px}
        Large {width:200px;height:500px}
        B {float:right; width:80px;height:40px}
        C {clear:both;height:20px}
    ",
    )
    .unwrap();
    ui.try_layout(400., 300.).unwrap();
    let b = ui.elements()[1].bounds;
    assert_eq!((b.w, b.h), (100., 60.));
    assert_eq!(ui.elements()[3].bounds.x, 320.);
    assert_eq!(ui.elements()[4].bounds.y, 100.);
    for decl in [
        "contain:size inline-size",
        "container-type:wide",
        "contain-intrinsic-size:-1px",
        "container:card /",
    ] {
        assert!(
            Ui::parse("<Root/>", &format!("Root{{{decl}}}")).is_err(),
            "{decl}"
        );
    }
}

#[test]
fn layer_tree_orders_direct_rules_sublayers_and_anonymous_blocks() {
    let mut ui = Ui::parse(
        "<Root><A/><B/><C/></Root>",
        "
        @layer kit.reset, kit.theme, app;
        @layer app { A { width: 80px; height: 80px !important } }
        @layer kit {
            A, B { width: 60px; height: 60px !important }
            @layer theme { A, B { width: 40px; height: 40px !important } }
        }
        @layer kit.reset { A, B { width: 20px; height: 20px !important } }
        @layer { C { width: 10px; height: 10px !important } }
        @layer { C { width: 30px; height: 30px !important } }
    ",
    )
    .unwrap();
    ui.try_layout(300., 200.).unwrap();
    for (i, expected) in [(1, (80., 20.)), (2, (60., 20.)), (3, (30., 10.))] {
        let rect = ui.elements()[i].bounds;
        assert_eq!((rect.w, rect.h), expected);
    }
    for bad in [
        "@layer a..b;",
        "@layer initial {}",
        "@layer a,;",
        "@layer 5 {}",
    ] {
        assert!(Ui::parse("<Root/>", bad).is_err(), "{bad}");
    }
}

#[test]
fn math_preserves_dimensions_and_distinguishes_remainder_signs() {
    let mut ui = Ui::parse(
        "<Root><Box/></Root>",
        "
        Box { --base: 3px; width: hypot(var(--base), 4px);
            height: calc(abs(-20%) + sign(-2px) * sqrt(9) * 1px);
            margin-left: mod(-5px, 3px);
            margin-top: calc(10px + rem(-5px, 3px) + pow(2, 3) * 1px);
        }",
    )
    .unwrap();
    for h in [100., 200.] {
        ui.try_layout(100., h).unwrap();
        let b = ui.elements()[1].bounds;
        assert_eq!((b.x, b.y, b.w, b.h), (1., 16., 5., h * 0.2 - 3.));
    }
    for invalid in [
        "mod(1px,0px)",
        "hypot(1px,2)",
        "sqrt(-1)",
        "pow(2px,2)",
        "log(0)",
        "sign(1,2)",
    ] {
        assert!(
            Ui::parse("<Root/>", &format!("Root{{width:{invalid}}}")).is_err(),
            "{invalid}"
        );
    }
}
