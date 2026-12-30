//! Logical multitouch input. The first two contacts determine the center,
//! zoom ratio and angle delta. A second contact cancels a pending tap.
use std::collections::BTreeMap;
use winit::event::{Touch, TouchPhase};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    Press(f32, f32),
    Drag(f32, f32),
    Release(f32, f32),
    Cancel,
    Transform {
        center: [f32; 2],
        translation: [f32; 2],
        zoom: f32,
        radians: f32,
    },
}
#[derive(Default)]
pub struct Contacts {
    points: BTreeMap<u64, [f32; 2]>,
    multi: bool,
}
impl Contacts {
    pub fn touch(&mut self, input: &Touch, scale: f64) -> Option<Gesture> {
        let p = input.location.to_logical::<f32>(scale);
        self.update(input.id, input.phase, [p.x, p.y])
    }
    pub fn cancel(&mut self) {
        self.points.clear();
        self.multi = false;
    }
    fn pair(&self) -> Option<([f32; 2], [f32; 2])> {
        let mut it = self.points.values();
        let [x, y] = *it.next()?;
        let [u, v] = *it.next()?;
        Some(([(x + u) * 0.5, (y + v) * 0.5], [u - x, v - y]))
    }
    pub fn update(&mut self, id: u64, phase: TouchPhase, p: [f32; 2]) -> Option<Gesture> {
        let [x, y] = p;
        match phase {
            TouchPhase::Started => {
                self.points.insert(id, p);
                self.multi = self.points.len() > 1;
                Some(if self.multi {
                    Gesture::Cancel
                } else {
                    Gesture::Press(x, y)
                })
            }
            TouchPhase::Moved => {
                let previous = self.pair();
                *self.points.get_mut(&id)? = p;
                if !self.multi {
                    return Some(Gesture::Drag(x, y));
                }
                let (old, [a, b]) = previous?;
                let (center, [c, d]) = self.pair()?;
                Some(Gesture::Transform {
                    center,
                    translation: [center[0] - old[0], center[1] - old[1]],
                    zoom: if a.hypot(b) > 0.001 {
                        c.hypot(d) / a.hypot(b)
                    } else {
                        1.
                    },
                    radians: (a * d - b * c).atan2(a * c + b * d),
                })
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.points.remove(&id)?;
                let release = !self.multi && phase == TouchPhase::Ended;
                if self.points.is_empty() {
                    self.multi = false;
                }
                Some(if release {
                    Gesture::Release(x, y)
                } else {
                    Gesture::Cancel
                })
            }
        }
    }
}
#[test]
fn pinch_then_release_does_not_tap() {
    let mut c = Contacts::default();
    c.update(1, TouchPhase::Started, [0., 0.]);
    assert_eq!(
        c.update(2, TouchPhase::Started, [10., 0.]),
        Some(Gesture::Cancel)
    );
    let Some(Gesture::Transform { zoom, radians, .. }) = c.update(2, TouchPhase::Moved, [0., 20.])
    else {
        panic!()
    };
    assert_eq!(zoom, 2.);
    assert!((radians - std::f32::consts::FRAC_PI_2).abs() < 0.0001);
    for i in [2, 1] {
        assert_eq!(
            c.update(i, TouchPhase::Ended, [1., 1.]),
            Some(Gesture::Cancel)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    Previous,
    Next,
    Activate,
    Cancel,
    Decrease,
    Increase,
}
/// A gamepad is optional. Poll in Scene::wake while the application is active.
#[cfg(all(
    feature = "gamepad",
    not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
))]
pub struct Gamepads(gilrs::Gilrs);
#[cfg(all(
    feature = "gamepad",
    not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
))]
impl Gamepads {
    pub fn open() -> Result<Self, String> {
        gilrs::Gilrs::new().map(Self).map_err(|e| e.to_string())
    }
    pub fn poll(&mut self) -> Option<Navigation> {
        use gilrs::{Button, EventType};
        while let Some(ev) = self.0.next_event() {
            if let EventType::ButtonPressed(button, _) = ev.event {
                return Some(match button {
                    Button::DPadLeft => Navigation::Decrease,
                    Button::DPadRight => Navigation::Increase,
                    Button::DPadUp => Navigation::Previous,
                    Button::DPadDown => Navigation::Next,
                    Button::South => Navigation::Activate,
                    Button::East => Navigation::Cancel,
                    _ => continue,
                });
            }
        }
        None
    }
}
