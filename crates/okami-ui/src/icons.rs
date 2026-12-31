use okami_core::{atomic::write_atomic_str, lua_config::config_dir};
use std::{cell::RefCell, collections::BTreeMap};
thread_local! {
 static GLYPHS:RefCell<BTreeMap<String,String>>=RefCell::new(std::fs::read_to_string(config_dir().join("icons.tsv")).unwrap_or_default().lines().filter_map(|l|l.split_once('\t')).map(|(k,v)|(k.to_owned(),v.to_owned())).collect());
}
pub fn glyph(key: &str, fallback: &str) -> String {
    GLYPHS.with(|g| {
        g.borrow()
            .get(key)
            .cloned()
            .unwrap_or_else(|| fallback.to_owned())
    })
}
pub fn set(key: &str, value: &str) -> Result<(), String> {
    if value.chars().count() > 4
        || value.chars().any(char::is_control)
        || key.chars().any(char::is_control)
    {
        return Err("Cole um símbolo curto".into());
    }
    GLYPHS.with(|g| {
        let mut next = g.borrow().clone();
        if value.is_empty() {
            next.remove(key);
        } else {
            next.insert(key.into(), value.into());
        }
        let raw = next
            .iter()
            .map(|(k, v)| format!("{k}\t{v}\n"))
            .collect::<String>();
        write_atomic_str(&config_dir().join("icons.tsv"), &raw).map_err(|e| e.to_string())?;
        *g.borrow_mut() = next;
        Ok(())
    })
}
