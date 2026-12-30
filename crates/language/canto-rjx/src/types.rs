//! Scalar record and unit-enum declarations for host input.
use super::{Model, escape};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};
fn type_name(name: &str) -> Result<(), String> {
    if !name.starts_with(|c: char| c.is_ascii_uppercase())
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || matches!(
            name,
            "Lifecycle"
                | "Resources"
                | "Event"
                | "Props"
                | "String"
                | "Default"
                | "None"
                | "Some"
                | "Result"
                | "Self"
                | "Vec"
                | "Option"
                | "Ok"
                | "Err"
        )
    {
        Err(format!("invalid type or variant name {name}"))
    } else {
        Ok(())
    }
}
impl Model {
    pub fn declarations<'a>(&mut self, mut rest: &'a str) -> Result<&'a str, String> {
        while rest.starts_with("struct ") || rest.starts_with("enum ") {
            let (kind, tail) = rest.split_once(' ').unwrap();
            let (name, tail) = tail.split_once('{').ok_or("expected type body")?;
            let name = name.trim();
            type_name(name)?;
            if self.records.contains_key(name) || self.enums.contains(name) {
                return Err(format!("duplicate type {name}"));
            }
            let (body, tail) = tail.split_once('}').ok_or("unclosed type")?;
            let parts = body.trim().trim_end_matches(',').split(',').map(str::trim);
            let code = &mut self.bindings.declarations;
            write!(
                code,
                "#[derive(Clone,Default,Debug,PartialEq)]\npub {kind} {name} {{"
            )
            .unwrap();
            if kind == "struct" {
                let mut fields = BTreeMap::new();
                for part in parts {
                    let (field, ty) = part.split_once(':').ok_or("expected name:type")?;
                    let (field, ty) = (field.trim(), ty.trim());
                    canto_parser::identifier(field)?;
                    if !matches!(ty, "String" | "bool" | "f32" | "i32" | "usize" | "u32")
                        || fields.insert(field.into(), ty.into()).is_some()
                    {
                        return Err(format!("invalid field {part}"));
                    }
                    write!(code, "pub {field}:{ty},").unwrap();
                }
                self.records.insert(name.into(), fields);
                code.push_str("}\n");
            } else {
                let mut seen = BTreeSet::new();
                code.push_str("#[default] ");
                for variant in parts {
                    type_name(variant)?;
                    if !seen.insert(variant) {
                        return Err(format!("duplicate variant {variant}"));
                    }
                    write!(code, "{variant},").unwrap();
                }
                self.enums.insert(name.into());
                writeln!(code,"}}\nimpl ::std::fmt::Display for {name} {{ fn fmt(&self,f:&mut ::std::fmt::Formatter<'_>)->::std::fmt::Result{{::std::fmt::Debug::fmt(self,f)}} }}").unwrap();
            }
            rest = tail.trim_start();
        }
        Ok(rest)
    }
    pub fn emit_field(&mut self, key: &str, kind: &str, out: &mut String) -> Result<(), String> {
        if let Some(record) = kind
            .strip_prefix("Vec<")
            .and_then(|s| s.strip_suffix('>'))
            .and_then(|s| self.records.get(s))
        {
            let fields = record
                .iter()
                .map(|(k, t)| format!("{k}:{t}"))
                .collect::<Vec<_>>()
                .join(",");
            write!(
                out,
                "<Prop name=\"{key}\" type=\"rows\" fields=\"{fields}\"/>"
            )
            .unwrap();
            self.bindings.field_types.insert(key.into(), kind.into());
        } else if self.enums.contains(kind) || self.records.contains_key(kind) {
            self.bindings.field_types.insert(key.into(), kind.into());
            write!(out, "<Prop name=\"{key}\" type=\"String\"/>").unwrap();
        } else if matches!(
            kind,
            "String" | "i32" | "f32" | "u32" | "usize" | "bool" | "Vec<String>"
        ) {
            write!(out, "<Prop name=\"{key}\" type=\"{}\"/>", escape(kind)).unwrap();
        } else {
            return Err(format!("unsupported RJX prop type {kind:?}"));
        }
        Ok(())
    }
}
#[test]
fn typed_inputs() {
    let xml=super::lower("component Page { struct User { id:String, age:u32 } enum Kind { Base, Edit } prop kind:Kind; prop list:Vec<User>; view{<ul>for user in &list { <li key={user.id}><span>{user.age}</span></li> }</ul>}}").unwrap();
    assert!(xml.contains("fields=\"age:u32,id:String\""));
    assert!(super::lower("component A{ struct Evil { x:Option<()> } view{<div/>}}").is_err());
}
