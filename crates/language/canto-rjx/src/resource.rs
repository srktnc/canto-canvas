use super::Model;
use std::fmt::Write;
impl Model {
    pub fn resource_adapter(&mut self, resources: &[(String, String)]) {
        if resources.is_empty() {
            return;
        }
        let code = &mut self.bindings.declarations;
        code.push_str("#[derive(Default)]\npub struct Resources {\n");
        for (key, ty) in resources {
            writeln!(code, "{key}: ::canto_canvas::runtime::Resource<{ty}>,").unwrap();
        }
        code.push_str("}\nimpl Resources {\n");
        for (key, ty) in resources {
            writeln!(code,r#"pub fn start_{key}(&mut self,props:&mut Props)->::canto_canvas::runtime::Reply<{ty},String>{{
    props.{key}_loading=true;
    props.{key}_error.clear();
    self.{key}.start()
}}
pub fn cancel_{key}(&mut self,props:&mut Props)->bool{{
    if !self.{key}.cancel() {{return false;}}
    props.{key}_loading=false;
    true
}}"#).unwrap();
        }
        code.push_str("pub fn poll(&mut self,props:&mut Props)->bool{\nuse ::canto_canvas::runtime::ResourceState;\nlet mut changed=false;\n");
        for (key, _) in resources {
            writeln!(
                code,
                r#"if self.{key}.poll(){{
    changed=true;
    props.{key}_loading=false;
    self.{key}.with(|state|match state{{
        ResourceState::Ready(v)=>props.{key}.clone_from(v),
        ResourceState::Failed(e)=>props.{key}_error.clone_from(e),
        _=>()
    }});
}}"#
            )
            .unwrap();
        }
        code.push_str("changed\n}\n}\n");
    }
}
#[test]
fn reserve_status_fields() {
    let src = "component App {resource title:String; prop title_loading:bool; view {<div/>}}";
    assert!(super::lower(src).is_err());
}
