//! Interface languages. English text is the key; a language file maps it to its translation.

use std::collections::{BTreeMap, HashMap};
use std::sync::RwLock;

pub struct Lang {
    pub code: String,
    pub name: String,
    map: BTreeMap<String, String>,
}

static MAP: RwLock<Option<HashMap<&'static str, &'static str>>> = RwLock::new(None);

/// Translates a fixed piece of interface text.
pub fn t(s: &'static str) -> &'static str {
    MAP.read().unwrap().as_ref().and_then(|m| m.get(s).copied()).unwrap_or(s)
}

fn read(code: &str, text: &str) -> Option<Lang> {
    let map: BTreeMap<String, String> = serde_json::from_str(text).ok()?;
    Some(Lang { code: code.into(), name: map.get("_name").cloned().unwrap_or_else(|| code.to_uppercase()), map })
}

/// Built-in languages, plus any `lang/*.json` next to the program.
pub fn available() -> Vec<Lang> {
    let mut v = vec![Lang { code: "en".into(), name: "English".into(), map: BTreeMap::new() }];
    v.extend(read("es", include_str!("../lang/es.json")));
    let dir = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("lang")));
    for f in dir.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        let p = f.path();
        let (Some(code), true) = (p.file_stem().and_then(|s| s.to_str()), p.extension().is_some_and(|e| e == "json")) else { continue };
        if let Some(l) = std::fs::read_to_string(&p).ok().and_then(|s| read(code, &s)) {
            v.retain(|o| o.code != l.code);
            v.push(l);
        }
    }
    v
}

/// Switches the language. The few kilobytes of text stay allocated on purpose.
pub fn select(l: &Lang) {
    let leak = |s: &String| -> &'static str { Box::leak(s.clone().into_boxed_str()) };
    *MAP.write().unwrap() = Some(l.map.iter().map(|(k, v)| (leak(k), leak(v))).collect());
}

#[cfg(test)]
mod tests {
    /// Every t("...") in the sources needs a Spanish entry, and no entry may be stale.
    #[test]
    fn spanish_is_complete() {
        let es: std::collections::BTreeMap<String, String> = serde_json::from_str(include_str!("../lang/es.json")).unwrap();
        let mut used = std::collections::BTreeSet::new();
        for src in [include_str!("app.rs"), include_str!("panels.rs"), include_str!("dialogs.rs"), include_str!("check.rs"), include_str!("widgets.rs")] {
            for (i, _) in src.match_indices("t(\"") {
                if i > 0 && src.as_bytes()[i - 1].is_ascii_alphanumeric() || src.as_bytes()[i.saturating_sub(1)] == b'_' {
                    continue;
                }
                let s = &src[i + 3..];
                used.insert(s[..s.find('"').unwrap()].to_string());
            }
            // texts that reach t() through a table are marked N("...")
            for (i, _) in src.match_indices("N(\"") {
                let s = &src[i + 3..];
                used.insert(s[..s.find('"').unwrap()].to_string());
            }
        }
        for (i, _) in include_str!("check.rs").match_indices("add(") {
            let s = &include_str!("check.rs")[i..];
            let line = &s[..s.find(";\n").unwrap_or(0)];
            if let Some(k) = line.split('"').nth(1) {
                used.insert(k.to_string());
            }
        }
        let missing: Vec<_> = used.iter().filter(|k| !es.contains_key(*k)).collect();
        assert!(missing.is_empty(), "missing in es.json: {missing:#?}");
        let stale: Vec<_> = es.keys().filter(|k| *k != "_name" && !used.contains(*k)).collect();
        assert!(stale.is_empty(), "unused in es.json: {stale:#?}");
    }
}
