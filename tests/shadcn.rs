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
