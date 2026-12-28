# Canto component language

Use UTF-8 XML, one root and a separate CSS file. The component compiler accepts a plain element or a Component wrapper with one visual root. Names are case-sensitive. A prop starts with a lowercase ASCII letter and uses letters, digits and underscores. Rust keywords are reserved. The compact and expanded declarations produce identical Rust.

```xml
<Component props="title:String, visible:bool, items:strings">
  <Window>
    <Text if="visible">{title}</Text>
    <Button each="item in items" key="item" id="choose" on-click="Choose">{item}</Button>
  </Window>
</Component>
```

Use String, bool, i32, u32, usize, f32 or strings. The last type maps to a vector of strings. A standalone declaration such as `<Prop name="title" type="String"/>` has the same meaning. Use curly braces inside text. Control attributes take bare names. Use on-click and bind-checked for Button, on-slide and bind-value for Slider. Both controls require IDs. A keyed loop needs distinct nonblank row values. Conditional and repeated elements belong below the root.

Compile with `canto check app.ui style.css` or `compiler::compile_file`. Plain `Ui::parse` loads static XML and does not evaluate component directives. See [components](components.md) for template and event APIs.

## Included components

`<Include src="panel.ui" prefix="left" prop-title="heading"/>` maps the included title prop to a declared heading prop of the same type in the caller. An ID such as save becomes left-save. Prefixes compose across nested includes. Use classes for shared component styles, since literal ID selectors still refer to final IDs. Unmapped props retain the shared-name behavior. Default children and named Fill content belong to the caller.
