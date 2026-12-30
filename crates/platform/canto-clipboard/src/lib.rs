#![cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub use arboard::{Clipboard, Error};
use canto_editor::Document;
/// A cut applies only after the host accepted the selected text.
pub fn edit(slot: &mut Option<Clipboard>, document: &mut Document, op: char) -> Result<(), Error> {
    if slot.is_none() {
        *slot = Some(Clipboard::new()?)
    }
    let clip = slot.as_mut().unwrap();
    match op {
        'v' => document.paste(&clip.get_text()?),
        'x' | 'c' if document.selections().any(|s| !s.is_empty()) => {
            let mut ranges = document
                .selections()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            ranges.sort_unstable_by_key(|s| s.start);
            let mut text = String::new();
            for (i, r) in ranges.into_iter().enumerate() {
                if i > 0 {
                    text.push('\n');
                }
                assert!(document.append_range(r, &mut text));
            }
            clip.set_text(text)?;
            if op == 'x' {
                document.insert("")
            }
        }
        _ => (),
    }
    Ok(())
}
