pub(super) use canto_style::expand;
#[cfg(test)]
mod tests {
    use crate::ui::Ui;
    #[test]
    fn function_parameters_resolve_in_caller_context() {
        let mut ui = Ui::parse(
            "<Box><Item/></Box>",
            "
            @function --times(--unit,--n) { result: calc(var(--unit) * var(--n)); }
            @function --quad(--v) { result: --times(var(--v),4); }
            Box { --gap: 3px; } Item {width: --quad(var(--gap)); height:--times(1em,2);}
        ",
        )
        .unwrap();
        ui.try_layout(200., 100.).unwrap();
        let r = ui.elements()[1].bounds;
        assert_eq!((r.w, r.h), (12., 28.));
        assert!(
            Ui::parse(
                "<Box/>",
                "@function --a(--x){result:--a(var(--x))} Box{height:--a(1px)}"
            )
            .is_err()
        );
    }
}
