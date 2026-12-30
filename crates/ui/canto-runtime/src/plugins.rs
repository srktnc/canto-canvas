//! Statically linked host extensions. No discovery, file or dynamic loading.
use super::Context;
use std::collections::{BTreeMap, BTreeSet};

/// A trusted function from the host. Dependencies and IDs are case-sensitive.
pub struct Plugin<'a> {
    pub id: &'a str,
    pub requires: &'a [&'a str],
    pub install: fn(&mut Context<'_>),
}
impl Context<'_> {
    pub fn has_plugin(&self, id: &str) -> bool {
        self.installed.contains(id) || self.parent.is_some_and(|p| p.has_plugin(id))
    }
    /// Validate the full dependency graph before invoking any callback.
    /// Missing dependencies, cycles and duplicate IDs cause no installations.
    /// A callback is ordinary trusted Rust and must not recursively install plugins.
    pub fn install_plugins(&mut self, plugins: &[Plugin<'_>]) -> Result<(), String> {
        let mut pending = BTreeMap::new();
        for plugin in plugins {
            if plugin.id.trim().is_empty()
                || plugin.id.trim() != plugin.id
                || self.has_plugin(plugin.id)
                || pending.insert(plugin.id, plugin).is_some()
            {
                return Err(format!("invalid or duplicate plugin {}", plugin.id));
            }
        }
        for plugin in plugins {
            for &id in plugin.requires {
                if !self.has_plugin(id) && !pending.contains_key(id) {
                    return Err(format!("{} requires missing plugin {id}", plugin.id));
                }
            }
        }
        let mut ready = BTreeSet::new();
        let mut order = Vec::with_capacity(pending.len());
        while !pending.is_empty() {
            let (&key, _) = pending
                .iter()
                .find(|(_, p)| {
                    p.requires
                        .iter()
                        .all(|id| ready.contains(id) || self.has_plugin(id))
                })
                .ok_or("cyclic plugin dependencies")?;
            ready.insert(key);
            order.push(pending.remove(key).unwrap());
        }
        for plugin in order {
            (plugin.install)(self);
            self.installed.insert(plugin.id.to_owned());
        }
        Ok(())
    }
}
#[test]
fn plugin_validation_precedes_callbacks() {
    let mut root = Context::default();
    let base = Plugin {
        id: "theme",
        requires: &[],
        install: |ctx| ctx.provide(42usize),
    };
    let cycle = Plugin {
        id: "panels",
        requires: &["panels"],
        install: |_| panic!(),
    };
    assert!(root.install_plugins(&[base, cycle]).is_err());
    assert!(root.get::<usize>().is_none());
    let base = Plugin {
        id: "theme",
        requires: &[],
        install: |ctx| ctx.provide(42usize),
    };
    let shell = Plugin {
        id: "shell",
        requires: &["theme"],
        install: |ctx| assert_eq!(ctx.get::<usize>(), Some(&42)),
    };
    root.install_plugins(&[shell, base]).unwrap();
    assert!(root.child().has_plugin("shell"));
}
