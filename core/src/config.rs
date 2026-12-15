//! The settings (doc/fcph_core.md#settings): each a declared key with its kind and default, kept in
//! `config.json` of the workspace (only what differs from its default). The page draws the settings
//! from these declarations. **No key and nothing of what was encrypted is ever among them.**

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Map, Value, json};

use crate::error::{Result, invalid};
use crate::util::{json_read, json_write};

pub struct Decl {
    pub key: &'static str,
    /// bool | int | choice | text
    pub kind: &'static str,
    pub default: Value,
    pub choice_list: Vec<&'static str>,
    pub min: i64,
    pub max: i64,
}

fn choice(key: &'static str, default: &str, choice_list: Vec<&'static str>) -> Decl {
    Decl { key, kind: "choice", default: json!(default), choice_list, min: 0, max: 0 }
}

fn flag(key: &'static str, default: bool) -> Decl {
    Decl { key, kind: "bool", default: json!(default), choice_list: Vec::new(), min: 0, max: 0 }
}

fn text(key: &'static str, default: &str) -> Decl {
    Decl { key, kind: "text", default: json!(default), choice_list: Vec::new(), min: 0, max: 0 }
}

pub fn decl_list() -> Vec<Decl> {
    vec![
        choice("app.language", "auto", vec!["auto", "en", "zh", "ja"]),
        // how a file is encrypted
        choice("encrypt.algorithm", crate::suite::SUITE_DEFAULT, crate::suite::SUITE_LIST.iter().map(|one| one.id).collect()),
        choice("encrypt.kdf", crate::kdf::KDF_DEFAULT, crate::kdf::KDF_LIST.iter().map(|one| one.id).collect()),
        // several things dropped at once: an encrypted file each, or all of them in one
        choice("encrypt.grouping", "each", vec!["each", "together"]),
        // where an encrypted file is written: beside what it was made of, or always in one folder
        choice("encrypt.outputMode", "beside", vec!["beside", "folder"]),
        text("encrypt.outputFolder", ""),
        // the suffix an encryption starts with (what follows the random name of the file it makes; '' : none,
        // the default); one encryption may name another (encrypt/start `extension`)
        text("encrypt.extension", ""),
        // where what a file holds is put back: beside the encrypted file, or always in one folder
        choice("decrypt.outputMode", "beside", vec!["beside", "folder"]),
        text("decrypt.outputFolder", ""),
        // the key made last: its kind and length, offered again
        choice("key.generateKind", crate::keygen::KIND_DEFAULT, crate::keygen::KIND_LIST.iter().map(|one| one.id).collect()),
        // the characters of a key of chosen characters; case not counted: capitals alone
        flag("key.generateLower", true),
        flag("key.generateUpper", true),
        flag("key.generateDigit", true),
        flag("key.generateSymbol", false),
        flag("key.generateCaseSensitive", true),
        Decl { key: "key.generateLength", kind: "int", default: json!(32), choice_list: Vec::new(), min: crate::keygen::LENGTH_MIN as i64, max: crate::keygen::LENGTH_MAX as i64 },
    ]
}

/// a suffix of an encrypted file as it may be: '' (none), or 1 to 8 letters and digits (a dot typed
/// before it is not part of it)
pub fn suffix_check(value: &str) -> Result<String> {
    let bare = value.trim().trim_start_matches('.');
    if bare.len() > 8 || !bare.chars().all(|one| one.is_ascii_alphanumeric()) {
        return Err(invalid("A suffix is at most 8 letters and digits, or none."));
    }
    Ok(bare.to_string())
}

/// what a text setting may hold
fn text_check(key: &str, value: &str) -> Result<()> {
    if key == "encrypt.extension" && suffix_check(value)? != value {
        return Err(invalid("A suffix is at most 8 letters and digits, or none."));
    }
    Ok(())
}

pub struct Config {
    file: PathBuf,
    decl_list: Vec<Decl>,
    held: Mutex<Map<String, Value>>,
}

impl Config {
    pub fn open(workspace: &Path) -> Result<Config> {
        let file = workspace.join("config.json");
        let held: Map<String, Value> = json_read(&file)?.unwrap_or_default();
        Ok(Config { file, decl_list: decl_list(), held: Mutex::new(held) })
    }

    pub fn get(&self, key: &str) -> Value {
        let decl = self.decl_list.iter().find(|one| one.key == key);
        if let Some(value) = self.held.lock().unwrap().get(key) {
            // a choice no longer offered (a file written by another version) reads as the default
            if decl.is_none_or(|one| one.kind != "choice" || value.as_str().is_some_and(|said| one.choice_list.contains(&said))) {
                return value.clone();
            }
        }
        decl.map(|one| one.default.clone()).unwrap_or(Value::Null)
    }

    pub fn text(&self, key: &str) -> String {
        self.get(key).as_str().unwrap_or("").to_string()
    }

    pub fn view(&self) -> Value {
        let mut value_by_key = Map::new();
        for decl in &self.decl_list {
            value_by_key.insert(decl.key.to_string(), self.get(decl.key));
        }
        let decl_list: Vec<Value> =
            self.decl_list.iter().map(|decl| json!({ "key": decl.key, "kind": decl.kind, "default": decl.default, "choiceList": decl.choice_list, "min": decl.min, "max": decl.max })).collect();
        json!({ "valueByKey": value_by_key, "declList": decl_list })
    }

    pub fn set(&self, key: &str, value: &Value) -> Result<()> {
        let decl = self.decl_list.iter().find(|one| one.key == key).ok_or_else(|| invalid(format!("there is no setting {key}")))?;
        let is_valid = match decl.kind {
            "bool" => value.is_boolean(),
            "int" => value.as_i64().is_some_and(|number| number >= decl.min && number <= decl.max),
            "text" => value.is_string(),
            _ => value.as_str().is_some_and(|text| decl.choice_list.contains(&text)),
        };
        if !is_valid {
            return Err(invalid(format!("{value} is no value of {key}")));
        }
        if decl.kind == "text" {
            text_check(key, value.as_str().unwrap_or(""))?;
        }
        let mut held = self.held.lock().unwrap();
        if *value == decl.default {
            held.remove(key);
        } else {
            held.insert(key.to_string(), value.clone());
        }
        json_write(&self.file, &*held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_kept_and_checked() {
        let dir = std::env::temp_dir().join(format!("fcph-test-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = Config::open(&dir).unwrap();
        assert_eq!(config.get("encrypt.algorithm"), "aes-256-gcm");
        config.set("encrypt.algorithm", &json!("serpent-256-ctr-hmac")).unwrap();
        assert!(config.set("encrypt.algorithm", &json!("rot13")).is_err());
        // no suffix by default
        assert_eq!(config.get("encrypt.extension"), "");
        assert!(config.set("encrypt.extension", &json!("tar.gz")).is_err());
        assert!(config.set("encrypt.extension", &json!("toolongsuffix")).is_err());
        config.set("encrypt.extension", &json!("dat")).unwrap();
        assert_eq!(Config::open(&dir).unwrap().get("encrypt.extension"), "dat");
        config.set("encrypt.extension", &json!("")).unwrap();
        assert_eq!(suffix_check(".bin").unwrap(), "bin");
        assert!(suffix_check("a/b").is_err());
        assert!(config.set("key.generateLength", &json!(4)).is_err());
        let again = Config::open(&dir).unwrap();
        assert_eq!(again.get("encrypt.algorithm"), "serpent-256-ctr-hmac");
        assert_eq!(again.get("encrypt.extension"), "");
        // back at its default, it is no longer written
        again.set("encrypt.algorithm", &json!("aes-256-gcm")).unwrap();
        assert!(!std::fs::read_to_string(dir.join("config.json")).unwrap().contains("algorithm"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
