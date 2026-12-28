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

## Typed row lists

Declare an object array with a standalone Prop. Give each record an independent string key so names and positions can change without changing the control ID.

```xml
<Component>
  <Prop name="tasks" type="rows" fields="id:String, title:String, done:bool, count:u32"/>
  <Window>
    <Row each="task in tasks" key="task.id">
      <Button id="open" on-click="Open">{task.title} ({task.count})</Button>
      <Text if="task.done">Complete</Text>
    </Row>
  </Window>
</Component>
```

```json
{"tasks":[{"id":"t1","title":"Proofread","done":false,"count":3}]}
```

The generated Rust property is `tasks: Vec<TasksRow>`. Row fields accept String, bool, i32, u32, usize and f32. Supply every field exactly once in the declaration and provide an exact object shape in JSON. The interpreter checks numeric ranges. A field in an if condition must be bool. A key must reference a unique nonblank String field of the current row. Key checks include rows hidden by a row condition. IDs need a key on every enclosing loop.

Use `row_keys(&event.target, "open")` to identify the record in a callback. Update its data and reconcile. Inside a keyed loop, bind controls to typed row fields. Shared scalar props remain read-only within a loop. Field access is limited to one level. Nested loops can refer to enclosing rows and iterate other top-level lists. Try `canto recipe library` to obtain a complete example.

### Editing a row

```xml
<Component>
  <Prop name="tracks" type="rows" fields="id:String, name:String, gain:f32, muted:bool"/>
  <Window>
    <Row each="track in tracks" key="track.id">
      <Button id="mute" bind-checked="track.muted">{track.name}</Button>
      <Slider id="level" bind-value="track.gain"/>
    </Row>
  </Window>
</Component>
```

Button bindings require a bool field and Slider bindings require f32. Render and reconcile apply the current model after restoring control state. Generated `update` and interpreted `dispatch` resolve keys against the current arrays, so a reordered record still receives its edit. An absent or ambiguous key in any enclosing loop prevents the write. Nested loops may bind an enclosing record. When a top-level list appears in multiple groups, the same record is shared by those groups. See the [compiled and interpreted tests](../tests/record_rows.rs).

## Included components

`<Include src="panel.ui" prefix="left" prop-title="heading"/>` maps the included title prop to a declared heading prop of the same type in the caller. An ID such as save becomes left-save. Prefixes compose across nested includes. Use classes for shared component styles, since literal ID selectors still refer to final IDs. Unmapped props retain the shared-name behavior. Default children and named Fill content belong to the caller.

## Interpreted programs

Use [compact.rs](../examples/compact.rs) for a complete native example. Run `cargo run --example compact`. The same source can go through the Rust compiler or `compiler::Program`. Use `Program::load` for includes, or `Program::parse` for a single embedded document. The top-level Component accepts `theme="dark"`, light, glass or minimal. Presets inject the foundation CSS layer and set the color preference before layout.

- `program.app(signal(json!({"flag":false})))` creates an App and connects bind-checked and bind-value to the signal through root bubble listeners. Register ID handlers with App::on. For named event routing, use the manual dispatch API below.
- `program.mount(read, events)` tracks signals read by a closure and applies the newest snapshot during `try_sync`. Handlers are provided by the host.
- `program.render(&data, previous)` checks a JSON object against the exact declared keys and types. Strings are data, including XML punctuation. Call `try_layout` before inspection or input. `program.dispatch(&ui, &mut data, &action)` reports an optional event name and whether a binding changed. Render again after a model change.
- On file changes call `program.reload(view_path, css_path, &data, &mut ui)`. It checks nested includes, data and the previous viewport before replacing the program and tree. An unchanged file returns false. Call render separately for data-only changes. Stable named elements preserve focus, selection where text matches, scroll and control state. Bound values override previous control values.
- Interpretations check the 100,000-node expansion guard on entry to each template element. Generated Rust has no corresponding runtime quota. Structural CSS selectors remain restricted with if/each. Compiled and interpreted snapshots use static rule matches. Use plain runtime XML for live selector rematching.

Run `canto check tests/inline/view.ui tests/inline/view.css --sizes 320x600,1440x900 --props tests/inline/data.json` to validate real data across custom sizes. See [paired measurements](../comparisons/components/README.md) for costs and tokenizer details.

## Animated PNG export

```sh
canto animate examples/export/view.ui examples/export/view.css target/motion.png --props examples/export/view.props.json --size 640x360 --frames 60 --fps 30
```

The CLI uses the same component loader as snapshot. Frame zero is at time
zero and frame i uses i/fps seconds. The example loops every two seconds.
Choose a new .png or .apng path. The CLI requires 1–36,000 frames and
1–240 fps. Application callbacks are omitted. Use an APNG-capable viewer
to see motion. See [the rendering API](rendering.md#animated-png-export)
for application-owned rendering.
