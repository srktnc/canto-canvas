//! Source changes are staged and validated on an isolated session.
use super::*;

fn sources(args: &Value) -> Result<Value, String> {
    let mut source = if let Some(recipe) = args.get("recipe") {
        if args.get("ui").is_some() || args.get("css").is_some() {
            return Err("choose a recipe or inline source".into());
        }
        let r = canto_canvas::compiler::recipes::recipe(recipe.as_str().ok_or("invalid recipe")?)
            .ok_or("unknown recipe")?;
        json!({"ui":r["ui"],"css":r["css"],"props":r["props"]})
    } else {
        json!({"ui":args["ui"],"css":args["css"]})
    };
    if let Some(props) = args.get("props") {
        if !props.is_object() {
            return Err("expected props object".into());
        }
        source["props"] = props.clone();
    }
    if let Some(list) = args.get("edits") {
        let edits = list
            .as_array()
            .filter(|v| v.len() <= 32)
            .ok_or("expected at most 32 edits")?;
        for edit in edits {
            let field = edit["field"]
                .as_str()
                .filter(|s| matches!(*s, "ui" | "css"))
                .ok_or("expected ui or css")?;
            let before = edit["from"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("expected nonempty source fragment")?;
            let after = edit["to"].as_str().ok_or("expected replacement")?;
            let text = source[field].as_str().ok_or("missing source")?;
            if text.match_indices(before).take(2).count() != 1 {
                return Err("expected a unique source match".into());
            }
            if text.len() - before.len() + after.len() > MAX_LINE as usize {
                return Err("patched source exceeds budget".into());
            }
            source[field] = text.replacen(before, after, 1).into();
        }
    }
    if source.to_string().len() > MAX_LINE as usize {
        return Err("source exceeds session limit".into());
    }
    Ok(source)
}
impl Session {
    pub(super) fn build_app(&mut self, args: &Value) -> Result<Value, String> {
        if args["revision"].as_u64() != Some(self.revision) {
            return Err("stale revision".into());
        }
        let source = sources(args)?;
        let mut candidate = Session {
            size: self.size,
            ..Default::default()
        };
        let preview = candidate.call(&json!({"name":"canto_set_view","arguments":source}))?;
        let install = args
            .get("install")
            .map_or(Ok(false), |v| v.as_bool().ok_or("expected boolean install"))?;
        if install {
            self.size = candidate.size;
            self.view = candidate.view;
            self.component = candidate.component;
            self.revision += 1;
        }
        Ok(
            json!({"source":source,"revision":self.revision,"installed":install,"elements":preview["elements"]}),
        )
    }
}
#[test]
fn probe_375_build() {
    let mut s = Session::default();
    let mut args = json!({"revision":0,"recipe":"mixer","edits":[{"field":"ui","from":"Studio output","to":"Custom audio"}]});
    assert!(
        s.build_app(&args).unwrap()["source"]["ui"]
            .as_str()
            .unwrap()
            .contains("Custom audio")
    );
    assert!(s.view.is_none());
    args["install"] = json!(true);
    s.build_app(&args).unwrap();
    assert!(s.build_app(&args).is_err());
    args["revision"] = json!(1);
    args["edits"][0]["from"] = json!("Text");
    assert!(s.build_app(&args).is_err());
    assert_eq!(s.revision, 1);
    args["edits"][0]["from"] = json!("Studio output");
    args["install"] = json!(false);
    super::outline::measure(375, "build_recipe_preview", || s.build_app(&args).unwrap());
}
