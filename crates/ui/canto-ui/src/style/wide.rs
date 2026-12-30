use super::Style;
pub(super) use canto_style::wide::{inherited, resets};
pub(super) fn remember_edges(style: &mut Style, key: &str, value: &str) {
    canto_style::wide::remember_edges(&mut style.computed, key, value)
}
pub(super) fn resolve(value: String, key: &str, parent: Option<&Style>) -> Result<String, String> {
    canto_style::wide::resolve(value, key, parent.map(|style| &style.computed))
}

#[cfg(test)]
mod tests {
    use crate::ui::Ui;
    #[test]
    fn explicit_and_implicit_inheritance() {
        let mut ui = Ui::parse(
            "<Box><Row><Text/></Row></Box>",
            "
        Box {font-size:24px; color:green; direction:rtl}
        Row { width:100px; color: red; color: unset }
        Text {font-size: initial; color: inherit; width:inherit; height:1em; direction:initial}",
        )
        .unwrap();
        ui.try_layout(400., 200.).unwrap();
        let r = ui.elements()[2].bounds;
        assert_eq!((r.w, r.h), (100., 14.));
        assert_eq!(ui.computed(2)["color"], "green");
        assert_eq!(ui.computed(2)["direction"], "ltr");
    }
}
