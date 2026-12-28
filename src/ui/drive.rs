//! Bounded, local UI interaction scripts. Actions only affect the supplied tree.
use super::{
    Action, Pointer, Ui,
    events::{Events, Key, ModifiersState, NamedKey},
};
use crate::compiler::Program;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Click {
        id: String,
    },
    Slide {
        id: String,
        value: f32,
    },
    Focus {
        id: String,
    },
    Key {
        key: String,
        #[serde(default)]
        shift: bool,
    },
    Expect {
        id: String,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        checked: Option<bool>,
        #[serde(default)]
        value: Option<f32>,
        #[serde(default)]
        focused: Option<bool>,
        #[serde(default)]
        exists: Option<bool>,
    },
}
impl Ui {
    /// Run up to 256 actions on a laid-out preview. Stops on the first failed
    /// assertion. Earlier successful interactions remain applied. No host callbacks.
    pub fn drive(
        &mut self,
        steps: &Value,
        mut model: Option<(&Program, &mut Value)>,
    ) -> Result<Value, String> {
        let (w, h) = self.size.ok_or("lay out the preview first")?;
        let list = steps
            .as_array()
            .filter(|s| !s.is_empty() && s.len() <= 256)
            .ok_or("expected 1 to 256 steps")?;
        let steps = list
            .iter()
            .map(|v| Step::deserialize(v).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        let mut events = Events::default();
        let mut actions = vec![];
        for (i, step) in steps.into_iter().enumerate() {
            let fail = |msg: &str| format!("step {}: {msg}", i + 1);
            let action = match step {
                Step::Expect {
                    id,
                    text,
                    checked,
                    value,
                    focused,
                    exists,
                } => {
                    let el = self.get(&id);
                    if exists == Some(false)
                        && text.is_none()
                        && checked.is_none()
                        && value.is_none()
                        && focused.is_none()
                    {
                        if el.is_some() {
                            return Err(fail(&format!("{id} still exists")));
                        }
                        continue;
                    }
                    let el = el.ok_or_else(|| fail(&format!("missing {id}")))?;
                    if exists == Some(false)
                        || text.is_some_and(|t| t != el.text)
                        || checked.is_some_and(|v| v != el.checked)
                        || value.is_some_and(|v| !v.is_finite() || (v - el.value).abs() > 1e-5)
                        || focused.is_some_and(|v| v != (self.focused_id() == Some(id.as_str())))
                    {
                        return Err(fail(&format!("expectation failed for {id}")));
                    }
                    continue;
                }
                Step::Focus { id } => {
                    if !events.focus(self, &id) {
                        return Err(fail("control cannot take focus"));
                    }
                    None
                }
                Step::Key { key, shift } => {
                    let key = match key.as_str() {
                        "Tab" => NamedKey::Tab,
                        "Enter" => NamedKey::Enter,
                        "Space" => NamedKey::Space,
                        "Escape" => NamedKey::Escape,
                        "ArrowLeft" => NamedKey::ArrowLeft,
                        "ArrowRight" => NamedKey::ArrowRight,
                        "ArrowUp" => NamedKey::ArrowUp,
                        "ArrowDown" => NamedKey::ArrowDown,
                        "Home" => NamedKey::Home,
                        "End" => NamedKey::End,
                        _ => return Err(fail("unsupported preview key")),
                    };
                    events.key(
                        self,
                        Key::Named(key),
                        if shift {
                            ModifiersState::SHIFT
                        } else {
                            ModifiersState::empty()
                        },
                        true,
                    )
                }
                Step::Click { ref id } | Step::Slide { ref id, .. } => {
                    let index = *self.index.get(id).ok_or_else(|| fail("unknown target"))?;
                    let el = &self.elements[index];
                    let b = el.bounds;
                    let (mut x, y) = b.center();
                    match step {
                        Step::Click { .. } if el.tag == "Button" => (),
                        Step::Slide { value, .. }
                            if el.tag == "Slider" && (0.0..=1.).contains(&value) && b.w > 14. =>
                        {
                            x = b.x + 7. + value * (b.w - 14.)
                        }
                        _ => return Err(fail("incorrect control kind, size or slider value")),
                    }
                    let (x, y) = self.world(index).transform_point(x, y);
                    if !(0.0..w).contains(&x)
                        || !(0.0..h).contains(&y)
                        || !self.interactive(index)
                        || self.hit(0, x, y, |e| {
                            matches!(e.tag.as_str(), "Button" | "Slider") && !e.disabled
                        }) != Some(index)
                    {
                        return Err(fail("control is hidden, covered or disabled"));
                    }
                    events.pointer(self, x, y, Pointer::Down);
                    let action = events.pointer(self, x, y, Pointer::Up);
                    if action.is_none() {
                        return Err(fail("activation did not reach target"));
                    }
                    action
                }
            };
            if let Some(action) = action {
                let mut event = None;
                if let Some((program, data)) = model.as_mut() {
                    let mut next = (**data).clone();
                    let result = program.dispatch(self, &mut next, &action)?;
                    event = result.event;
                    if result.changed {
                        let mut view = program.render(&next, Some(self))?;
                        view.try_layout(w, h)?;
                        *self = view;
                        **data = next;
                        events = Events::default();
                    }
                }
                let (target, value) = match action {
                    Action::Click(id) => (id, None),
                    Action::Slide(id, v) => (id, Some(v)),
                };
                actions.push(json!({"target":target,"value":value,"event":event}));
            }
            self.try_layout(w, h)?;
        }
        Ok(json!({"steps":list.len(),"actions":actions,"focus":self.focused_id()}))
    }
}

#[test]
fn actions_and_assertions_follow_bound_state() {
    let program=Program::parse("<Component props='gain:f32,mute:bool'><Window><Slider id='level' bind-value='gain'/><Button id='switch' bind-checked='mute' on-click='Toggle'>Toggle</Button><Text if='mute' id='notice'>Muted</Text></Window></Component>","Button,Slider,Text{height:30px}").unwrap();
    let mut data = json!({"gain":0.5,"mute":false});
    let mut ui = program.render(&data, None).unwrap();
    ui.try_layout(320., 200.).unwrap();
    let steps = json!([{"op":"slide","id":"level","value":0.25},{"op":"key","key":"ArrowRight"},{"op":"expect","id":"level","value":0.3},{"op":"click","id":"switch"},{"op":"expect","id":"notice","text":"Muted"},{"op":"expect","id":"switch","checked":true,"focused":true}]);
    let report = ui.drive(&steps, Some((&program, &mut data))).unwrap();
    assert_eq!(report["actions"][2]["event"], "Toggle");
    assert_eq!(data["mute"], true);
    assert!(
        ui.drive(&json!([{"op":"expect","id":"notice","exists":false}]), None)
            .is_err()
    );
    assert!(
        ui.drive(&json!([{"op":"click","id":"notice"}]), None)
            .is_err()
    );
}
