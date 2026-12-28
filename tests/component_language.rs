use canto_canvas::compiler::compile;
#[test]
fn compact_props_are_the_same_typed_contract() {
    let compact = r#"<Component props="name:String, active:bool, items:strings"><Window><Text if="active">{name}</Text><Text each="item in items">{item}</Text></Window></Component>"#;
    let full=compact.replace(r#"<Component props="name:String, active:bool, items:strings">"#,r#"<Component><Prop name="name" type="String"/><Prop name="active" type="bool"/><Prop name="items" type="Vec&lt;String&gt;"/>"#);
    assert_eq!(
        compile(compact, "").unwrap().rust,
        compile(&full, "").unwrap().rust
    );
    for bad in ["x:bool,x:u32", "x", "x:unknown", "fn:String", "x:bool,"] {
        assert!(
            compile(
                &format!("<Component props='{bad}'><Window/></Component>"),
                ""
            )
            .is_err()
        );
    }
}
