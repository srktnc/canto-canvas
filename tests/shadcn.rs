#![cfg(feature = "shadcn")]
use canto_canvas::{shadcn, ui::Ui};
#[test]
fn theme_and_overrides_work_on_native_nodes() {
    let css = shadcn::stylesheet("#submit{width:126px}");
    for class in ["", "dark"] {
        let view = format!(
            r#"<Window class="{class}"><Button id="submit" class="primary">Save</Button></Window>"#
        );
        let mut ui = Ui::parse(&view, &css).unwrap();
        ui.try_layout(320., 240.).unwrap();
        assert_eq!(ui.get("submit").unwrap().bounds.w, 126.);
    }
}

#[test]
fn accessible_control_gallery_mounts_in_both_themes() {
    use shadcn::{Control, Overlay};
    for theme in ["", "dark"] {
        let controls = [
            Control::CheckBox(true).view("terms", "Read & agree"),
            Control::Input.view("input", "Email"),
            Control::Slider.view("range", "Volume"),
            shadcn::options("cmd", &["Choose", "Open"], "open", None),
            shadcn::accordion("more", "More", "Details", true),
            shadcn::Carousel::default().view("cards", &["First", "Second"]),
            Overlay::Dialog.view("help", "About", "Esc to close"),
            shadcn::skeleton(2),
            shadcn::toast("Saved", false),
            shadcn::progress(42),
        ]
        .concat();
        let mut ui = Ui::parse(
            &format!("<Window class='{theme}'>{controls}</Window>"),
            &shadcn::stylesheet(""),
        )
        .unwrap();
        ui.try_layout(720., 840.).unwrap();
        assert!(ui.get("terms").unwrap().checked);
        assert!(ui.get("cmd-1").is_some());
        #[cfg(feature = "desktop")]
        {
            let tree = ui.accessibility_tree(1.);
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.role() == accesskit::Role::Dialog)
            );
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.role() == accesskit::Role::CheckBox
                        && n.toggled() == Some(accesskit::Toggled::True))
            );
        }
    }
}
