# Canto shadcn

The shadcn feature ships with the default Canto Canvas application build. The independent `canto-shadcn` package contains colors, state machines and markup builders. It has no window or GPU dependency.

![Native release planner](../../../docs/planner.png)

From a checkout, run `cargo run --locked --example shadcn` or append `-- --dark`. Set the form controls, select a day, schedule the handoff and reset it.

## Retained views

```rust
use canto_canvas::{shadcn::{self, Control}, ui::Ui};

fn view() -> Result<Ui, String> {
    let button = Control::Primary.view("save", "Save changes");
    let xml = format!("<Window class='dark'>{button}</Window>");
    Ui::parse(&xml, &shadcn::stylesheet("Window { padding: 24px; }"))
}
```

The application owns event dispatch, data and focus restoration. Use `Disclosure::show` and `dismiss` to track the trigger for dialogs, sheets, tooltips and popovers. `Choice` skips disabled entries. Filtered `options` keep the original numeric IDs. `Control::Input` creates a Canvas slot for an Editor. The slot itself does not process keyboard input.

Build tabs, accordions and carousel controls with `tabs`, `accordion` and `Carousel`. The `calendar` helper validates Gregorian dates and emits day buttons. Use `toast` for status and alert text, `progress` for a percentage meter and `skeleton` for placeholders. Labels are escaped. Supply unique stable IDs and handle clicks in Rust.

## Native panels

Use `canto_canvas::design::themed_widgets(shadcn::DARK)` for a widget panel. Custom Canvas painters can call `DARK.button(selected, hovered, focused)` to resolve surface, border, radius and foreground. For existing styles use `DARK.application(css)` or `LIGHT.application(css)`. They add namespaced variables such as `--cn-card` and `--cn-fg` without changing control size. Put overrides last. These adapters keep scene geometry and data colors under application control.

Adapted from [shadcn/ui](https://ui.shadcn.com/). Copyright (c) 2023 shadcn. Distribute the [MIT notice](src/licenses/shadcn-MIT.txt) with the adapted styles.
