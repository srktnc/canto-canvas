//! Thread-affine sessions use integer IDs so stale handles never dereference freed memory.
use super::*;
use canto_canvas::compiler::Program;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Mount {
        ui: String,
        #[serde(default)]
        css: String,
        #[serde(default)]
        props: Option<Value>,
        width: u32,
        height: u32,
    },
    Set {
        props: Value,
    },
    Resize {
        width: u32,
        height: u32,
    },
    Drive {
        steps: Value,
    },
    Inspect,
}
struct View {
    program: Program,
    data: Value,
    ui: Ui,
    size: [u32; 2],
}
impl View {
    fn create(
        program: &Program,
        data: &Value,
        old: Option<&Ui>,
        [w, h]: [u32; 2],
    ) -> Result<Ui, String> {
        if w.min(h) == 0 || w.max(h) > 8192 || w * h > 16_777_216 {
            return Err("invalid dimensions".into());
        }
        let mut ui = program.render(data, old)?;
        ui.try_layout(w as f32, h as f32)?;
        Ok(ui)
    }
    fn report(&self, events: Value) -> Value {
        let nodes:Vec<_>=self.ui.elements().iter().map(|e|{
    let r=e.bounds;
    json!({"id":e.id,"tag":e.tag,"text":e.text,"checked":e.checked,"value":e.value,"bounds":[r.x,r.y,r.w,r.h]})
   }).collect();
        json!({"props":self.data,"size":self.size,"focus":self.ui.focused_id(),"events":events,"nodes":nodes})
    }
}
#[derive(Default)]
pub struct Session(Option<View>);
impl Session {
    fn apply(&mut self, input: &str) -> Result<Value, String> {
        if input.len() > 1024 * 1024 {
            return Err("request exceeds 1 MiB".into());
        }
        let command: Command = serde_json::from_str(input).map_err(|e| e.to_string())?;
        if let Command::Mount {
            ui,
            css,
            props,
            width,
            height,
        } = command
        {
            let program = Program::parse(&ui, &css)?;
            let data = props.unwrap_or_else(|| json!({}));
            let size = [width, height];
            let ui = View::create(&program, &data, None, size)?;
            self.0 = Some(View {
                program,
                data,
                ui,
                size,
            });
            return Ok(self.0.as_ref().unwrap().report(Value::Null));
        }
        let view = self.0.as_mut().ok_or("mount a component first")?;
        let mut events = Value::Null;
        match command {
            Command::Set { props } => {
                view.ui = View::create(&view.program, &props, Some(&view.ui), view.size)?;
                view.data = props;
            }
            Command::Resize { width, height } => {
                if width.min(height) == 0 || width.max(height) > 8192 || width * height > 16_777_216
                {
                    return Err("invalid dimensions".into());
                }
                view.ui.try_layout(width as f32, height as f32)?;
                view.size = [width, height];
            }
            Command::Drive { steps } => {
                events = view
                    .ui
                    .drive(&steps, Some((&view.program, &mut view.data)))?
            }
            Command::Inspect => (),
            Command::Mount { .. } => unreachable!(),
        }
        Ok(view.report(events))
    }
    pub fn request(&mut self, input: &str) -> String {
        match self.apply(input) {
            Ok(value) => value,
            Err(e) => json!({"error":e}),
        }
        .to_string()
    }
}
thread_local! {static VIEWS:RefCell<HashMap<u64,Session>>=RefCell::default();}
#[unsafe(no_mangle)]
pub extern "C" fn canto_open_v2() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    catch_unwind(|| {
        let Ok(id) = NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        else {
            return 0;
        };
        VIEWS.with_borrow_mut(|views| {
            views.insert(id, Session::default());
        });
        id
    })
    .unwrap_or(0)
}
#[unsafe(no_mangle)]
pub extern "C" fn canto_close_v2(id: u64) -> bool {
    catch_unwind(|| VIEWS.with_borrow_mut(|views| views.remove(&id).is_some())).unwrap_or(false)
}
/// # Safety
/// input must be readable for len bytes until return. Free any non-null reply once with canto_free_v1.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn canto_send_v2(id: u64, input: *const u8, len: usize) -> *mut c_char {
    if input.is_null() || len > 1024 * 1024 {
        return std::ptr::null_mut();
    }
    // SAFETY: caller holds a readable byte range for this call.
    let Ok(input) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(input, len) }) else {
        return std::ptr::null_mut();
    };
    let response = catch_unwind(|| {
        VIEWS.with_borrow_mut(|views| views.get_mut(&id).map(|session| session.request(input)))
    });
    match response {
        Ok(Some(reply)) => CString::new(reply).map_or(std::ptr::null_mut(), CString::into_raw),
        Ok(None) => std::ptr::null_mut(),
        Err(_) => {
            canto_close_v2(id);
            std::ptr::null_mut()
        }
    }
}
#[test]
fn handles_are_thread_bound_and_double_close_is_safe() {
    let id = canto_open_v2();
    assert_ne!(id, 0);
    assert!(
        !std::thread::spawn(move || canto_close_v2(id))
            .join()
            .unwrap()
    );
    assert!(canto_close_v2(id));
    assert!(!canto_close_v2(id));
    // SAFETY: empty buffer remains readable for zero bytes.
    assert!(unsafe { canto_send_v2(id, b"".as_ptr(), 0) }.is_null());
}
#[test]
fn failed_replacements_preserve_bound_state() {
    let mut s = Session::default();
    s.apply(include_str!("../session.jsonl").lines().next().unwrap())
        .unwrap();
    s.apply(r#"{"op":"drive","steps":[{"op":"click","id":"toggle"}]}"#)
        .unwrap();
    assert!(
        s.apply(r#"{"op":"set","props":{"active":"wrong"}}"#)
            .is_err()
    );
    assert!(
        s.apply(r#"{"op":"mount","ui":"<","width":32,"height":32}"#)
            .is_err()
    );
    let out = s
        .apply(r#"{"op":"resize","width":200,"height":160}"#)
        .unwrap();
    assert_eq!(out["props"]["active"], true);
    assert_eq!(out["size"], json!([200, 160]));
}
