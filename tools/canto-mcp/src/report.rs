//! Layout hints are conservative. Pixel differences use rendered RGBA at time zero.
use super::*;
use image::RgbaImage;

pub(super) fn difference(
    reference: &RgbaImage,
    current: &RgbaImage,
    tolerance: u8,
) -> Result<Value, String> {
    let (w, h) = reference.dimensions();
    if (w, h) != current.dimensions() {
        return Err("reference dimensions differ".into());
    }
    let mut tiles = [[0u32; 8]; 8];
    let mut max_delta = 0;
    let mut changed = 0;
    for ((x, y, before), after) in reference.enumerate_pixels().zip(current.pixels()) {
        let delta = before
            .0
            .into_iter()
            .zip(after.0)
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap();
        max_delta = max_delta.max(delta);
        if delta > tolerance {
            tiles[(y * 8 / h) as usize][(x * 8 / w) as usize] += 1;
            changed += 1;
        }
    }
    Ok(
        json!({"changed":changed,"maxDelta":max_delta,"fraction":changed as f64/(w*h) as f64,"tiles":tiles,"tolerance":tolerance}),
    )
}

impl Session {
    pub(super) fn report(&mut self, args: &Value) -> Result<Value, String> {
        let (width, height) = self.size.ok_or("set a view first")?;
        let tolerance = args.get("tolerance").map_or(Ok(0), |value| {
            value
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .ok_or("invalid tolerance")
        })?;
        let visual = match args.get("visual").map_or(Some("skip"), Value::as_str) {
            Some("skip") => Value::Null,
            Some("clear") => {
                self.reference = None;
                json!({"cleared":true})
            }
            Some(mode @ ("compare" | "record")) => {
                if mode == "compare" && self.reference.is_none() {
                    return Err("record a reference first".into());
                }
                let pixels =
                    image::load_from_memory_with_format(&self.png()?, image::ImageFormat::Png)
                        .map_err(|e| e.to_string())?
                        .into_rgba8();
                if mode == "record" {
                    self.reference = Some((self.revision, pixels));
                    json!({"recorded":self.revision})
                } else {
                    let (revision, reference) = self.reference.as_ref().unwrap();
                    let mut report = difference(reference, &pixels, tolerance)?;
                    report["referenceRevision"] = json!(revision);
                    report
                }
            }
            _ => return Err("unknown visual mode".into()),
        };
        let ui = self.view.as_ref().ok_or("set a view first")?;
        let mut issues = vec![];
        let nodes=ui.elements().iter().enumerate().map(|(index,el)|{
            let b=el.bounds;
            let bounds=[b.x,b.y,b.w,b.h];
            let issue=if bounds.iter().any(|v|!v.is_finite()){Some("invalid-bounds")}
                else if b.w<=0. || b.h<=0.{Some("empty-box")}
                else if b.x<0. || b.y<0. || b.x+b.w>width as f32 || b.y+b.h>height as f32{Some("outside-viewport")}
                else{None};
            if let Some(code)=issue {issues.push(json!({"index":index,"code":code}))}
            json!({"index":index,"parent":el.parent_index(),"id":el.id,"tag":el.tag,"bounds":bounds,"checked":el.checked,"value":el.value})
        }).collect::<Vec<_>>();
        Ok(
            json!({"revision":self.revision,"width":width,"height":height,"nodes":nodes,"layoutHints":issues,"visual":visual}),
        )
    }
}

#[test]
fn report_distinguishes_layout_hints_and_tile_changes() {
    let mut session = Session::default();
    session.call(&json!({"name":"canto_set_view","arguments":{"ui":"<Window><Box id='x'/></Window>","css":"Box{width:110px;height:20px}","width":80}})).unwrap();
    let report = session.call(&json!({"name":"canto_report"})).unwrap();
    assert_eq!(report["nodes"][1]["parent"], 0);
    assert_eq!(report["layoutHints"][0]["code"], "outside-viewport");
    assert!(session.report(&json!({"visual":"compare"})).is_err());
    let a = RgbaImage::new(24, 16);
    let mut b = a.clone();
    b.put_pixel(23, 15, image::Rgba([0, 7, 0, 0]));
    let diff = difference(&a, &b, 6).unwrap();
    assert_eq!(diff["tiles"][7][7], 1);
    assert_eq!(difference(&a, &b, 7).unwrap()["changed"], 0);
    assert!(difference(&b, &RgbaImage::new(1, 1), 0).is_err());
}
#[test]
#[ignore = "requires a GPU"]
fn visual_reference_survives_view_replacement() {
    let mut session = Session::default();
    let mut p = json!({"name":"canto_set_view","arguments":{"ui":"<Window/>","css":"Window{background:red}","width":24,"height":16}});
    session.call(&p).unwrap();
    session.report(&json!({"visual":"record"})).unwrap();
    p["arguments"]["css"] = json!("Window{background:blue}");
    session.call(&p).unwrap();
    let r = session.report(&json!({"visual":"compare"})).unwrap();
    assert_eq!(r["visual"]["changed"], 384);
    assert_eq!(r["visual"]["referenceRevision"], 1);
    assert_eq!(r["revision"], 2);
    session.report(&json!({"visual":"clear"})).unwrap();
    assert!(session.reference.is_none());
}
