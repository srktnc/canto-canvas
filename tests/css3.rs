//! Regression coverage for the CSS engine's third development cycle.
use canto_canvas::ui::Ui;
fn sample(css: &str) -> Ui {
    let mut ui = Ui::parse("<Root id='root'><A/><B id='b'/></Root>", css).unwrap();
    ui.try_layout(240., 120.).unwrap();
    ui
}

#[test]
fn custom_property_aliases_use_declaring_scope() {
    let mut ui = sample(
        "Root{--alias:calc(var(--n) + 2px);--n:10px;--invalid:var(--unknown)} B{--n:40px;--unknown:20px;width:var(--alias);height:var(--invalid, 9px)}",
    );
    let b = ui.get("b").unwrap().bounds;
    assert_eq!((b.w, b.h), (12., 9.));
    ui.set_variable("root", "--n", "25px").unwrap();
    ui.try_layout(240., 120.).unwrap();
    assert_eq!(ui.get("b").unwrap().bounds.w, 27.);
}

#[test]
fn place_shorthands_preserve_safe_and_unsafe_axes() {
    let ui = sample(
        "Root{display:grid;grid:60px 60px / 240px;place-items:safe center unsafe end} B{width:32px;height:12px}",
    );
    let b = ui.get("b").unwrap().bounds;
    assert_eq!((b.x, b.y), (208., 84.));
    let ui = sample(
        "Root{display:grid;grid:60px 60px / 240px} B{place-self:safe center;width:32px;height:12px}",
    );
    let b = ui.get("b").unwrap().bounds;
    assert_eq!((b.x, b.y), (104., 84.));
    assert!(Ui::parse("<Root/>", "Root{place-items:safe}").is_err());
}

#[test]
fn named_style_query_skips_shadowing_unnamed_ancestors() {
    let mut ui=Ui::parse("<Root id='root'><Card><B/></Card></Root>","Root{container-name:outer;--density:compact} Card{--density:large}B{width:10px;height:10px}@container outer style(--density: compact){B{width:70px}}@container unknown style(--density){B{height:2px}}").unwrap();
    ui.try_layout(240., 120.).unwrap();
    let b = ui.elements()[2].bounds;
    assert_eq!((b.w, b.h), (70., 10.));
    ui.set_variable("root", "--density", "relaxed").unwrap();
    ui.try_layout(240., 120.).unwrap();
    assert_eq!(ui.elements()[2].bounds.w, 10.);
}

#[test]
fn repeated_anchors_can_match_different_parent_branches() {
    let ui = sample("A,B{& + &{width:50px}} B,#special{&{height:18px}} Root B{height:30px}");
    let b = ui.get("b").unwrap().bounds;
    assert_eq!((b.w, b.h), (50., 18.));
}

#[test]
fn emergency_breaks_preserve_intrinsic_word_size() {
    let width = |mode: &str| {
        let mut ui=Ui::parse("<Root><Text>unbreakable</Text></Root>",&format!("Root{{display:grid;grid-template-columns:min-content}} Text{{overflow-wrap:{mode}}}")).unwrap();
        ui.try_layout(300., 200.).unwrap();
        ui.elements()[1].bounds.w
    };
    assert_eq!(width("break-word"), width("normal"));
    assert!(width("anywhere") < width("break-word"));
}

#[test]
fn border_images_accept_independent_ordered_groups() {
    for value in [
        "round space 4 fill / 6px / 1 url(frame)",
        "4 // 1 url(frame) round",
        "stretch url(frame) 4",
    ] {
        sample(&format!("B{{border-image:{value}}}"));
    }
    for value in ["round 4 round", "url(a) url(b)", "4 url(a) 8", "4 /"] {
        assert!(
            Ui::parse("<B/>", &format!("B{{border-image:{value}}}")).is_err(),
            "{value}"
        );
    }
}

#[test]
fn linear_component_transfer_can_start_at_source_alpha() {
    let parse = |channels: &str| {
        Ui::parse_with_filters(
            "<Box/>",
            "Box{filter:url(#f)}",
            &format!(
                "<filter id='f'><feOffset dx='20'/><feComponentTransfer in='SourceAlpha' result='alpha'><feFuncA type='linear' slope='.5'/>{channels}</feComponentTransfer><feOffset in='alpha' dx='4'/></filter>"
            ),
        )
    };
    assert!(parse("<feFuncR type='linear' intercept='.25'/>").is_ok());
    assert!(parse("<feFuncB type='gamma'/>").is_err());
    assert!(parse("<feFuncA type='identity'/>").is_err());
}

#[test]
fn oblique_child_rotation_matches_projected_corners_and_backface() {
    let ui = sample(
        "Root{transform-style:preserve-3d}B{width:60px;height:20px;transform:rotate3d(1,1,0,180deg)}",
    );
    // A half-turn around x=y exchanges the local X and Y axes.
    assert_eq!(ui.inspect_at(30., 30.), Some(2));
    assert_ne!(ui.inspect_at(5., 10.), Some(2));
    let hidden = sample(
        "Root{transform-style:preserve-3d}B{width:60px;height:20px;transform:rotate3d(1,1,0,180deg);backface-visibility:hidden}",
    );
    assert_ne!(hidden.inspect_at(30., 10.), Some(2));
}

#[test]
fn additive_tracks_preserve_the_underlying_transform() {
    let mut ui = sample(
        "B{width:20px;height:10px;transform:translateX(50px);animation:slide 1s linear forwards;animation-composition:add}@keyframes slide{to{transform:translateX(100%)}}",
    );
    for (ms, x) in [(0, 50.), (500, 60.), (1000, 70.)] {
        ui.advance_animations(std::time::Duration::from_millis(ms));
        assert_eq!(ui.inspect_at(x + 1., 5.), Some(2));
        assert_ne!(ui.inspect_at(x - 1., 5.), Some(2));
    }
}
