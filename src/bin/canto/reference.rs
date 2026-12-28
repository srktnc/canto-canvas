use super::{HELP, Result};
use canto_canvas::compiler::schema;
const QUICK: &str = include_str!("../../../llms.txt");
const LANGUAGE: &str = include_str!("../../../docs/ui-language.md");
pub fn reference(topic: &str) -> Result<String> {
    let catalog = schema::catalog();
    match topic {
        "quick" => Ok(QUICK.into()),
        "ui" => Ok(LANGUAGE.into()),
        "css" => Ok(include_str!("../../../CSS_SUPPORT.md").into()),
        "runtime" => Ok(include_str!("../../../docs/runtime.md").into()),
        "all" => Ok(format!(
            "{QUICK}\n## CLI {}\n\n```text\n{HELP}\n```\n\n{LANGUAGE}\n## Supported vocabulary\n\n```json\n{}\n```\n",
            env!("CARGO_PKG_VERSION"),
            serde_json::to_string_pretty(&catalog)?
        )),
        name if !catalog["controls"][name].is_null() => {
            Ok(serde_json::to_string_pretty(&catalog["controls"][name])?)
        }
        _ => Err("expected quick, ui, css, runtime, all, Button or Slider".into()),
    }
}
