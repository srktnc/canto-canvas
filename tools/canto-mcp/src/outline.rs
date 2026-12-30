//! Bounded semantic pages let a client inspect one part of the retained tree.
use super::*;
impl Session {
    pub(super) fn outline(&self, args: &Value) -> Result<Value, String> {
        let index = |name: &str, default| {
            args.get(name).map_or(Ok(default), |n| {
                n.as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or("expected nonnegative integer")
            })
        };
        let start = index("start", 0)?;
        let limit = index("limit", 48)?;
        let ui = self.view.as_ref().ok_or("set a view first")?;
        let nodes = ui.elements();
        if !(1..=128).contains(&limit) || start > nodes.len() {
            return Err("invalid outline page".into());
        }
        let end = (start + limit).min(nodes.len());
        let page=nodes[start..end].iter().enumerate().map(|(offset,el)|{
            let i=start+offset;
            let label=ui.attribute(i,"aria-label").unwrap_or(&el.text);
            let role=ui.attribute(i,"role").unwrap_or(&el.tag);
            json!({"index":i,"parent":el.parent_index(),"id":el.id,"role":role,
            "label":label.chars().take(120).collect::<String>(),
            "disabled":ui.attribute(i,"disabled")==Some("true"),
            "checked":el.checked,"action":match el.tag.as_str(){"Button"=>Some("click"),"Slider"=>Some("slide"),_=>None}})
        }).collect::<Vec<_>>();
        Ok(
            json!({"revision":self.revision,"total":nodes.len(),"next":(end<nodes.len()).then_some(end),"nodes":page}),
        )
    }
}
#[cfg(test)]
pub(super) fn measure<T>(id: u16, label: &str, mut run: impl FnMut() -> T) {
    let mut values = Vec::new();
    for i in 0..35 {
        let start = std::time::Instant::now();
        let out = std::hint::black_box(run());
        let ns = start.elapsed().as_nanos();
        drop(out);
        if i >= 4 {
            values.push(ns);
        }
    }
    values.sort_unstable();
    println!("SAMPLE {id},{label},{},{}", values[15], values[29]);
}
#[test]
fn probe_374_outline() {
    let mut s = Session::default();
    let xml = format!(
        "<Window><Button id='save' aria-label='Save file'>Save</Button>{}</Window>",
        "<Text>Note</Text>".repeat(100)
    );
    s.call(&json!({"name":"canto_set_view","arguments":{"ui":xml,"css":""}}))
        .unwrap();
    let page = s.outline(&json!({"start":1,"limit":1})).unwrap();
    assert_eq!(page["nodes"][0]["label"], "Save file");
    assert_eq!(page["nodes"][0]["parent"], 0);
    assert_eq!(page["next"], 2);
    assert!(s.outline(&json!({"limit":129})).is_err());
    measure(374, "outline_48_nodes", || s.outline(&Value::Null).unwrap());
}
