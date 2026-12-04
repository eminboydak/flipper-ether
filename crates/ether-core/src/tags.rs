//! Tag defteri — NFC/RFID UID → masa içeriği (gizemli mesaj, URL, sahne).
//!
//! Donanımsız saf mantık: TOML yükler, UID'yi normalize ederek arar.
//! Cihaz tarafı akış (nfc dump → dosya → buradan lookup) donanım gelince
//! entegre edilecek — bkz. docs/research.md §1.

use serde::Deserialize;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TagError {
    #[error("tag defteri okunamadı: {0}")]
    Io(String),
    #[error("tag defteri çözümlenemedi: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TagEntry {
    /// UID (cihaz formu: "04:A3:2B:..." — arama normalize edilerek yapılır)
    pub uid: String,
    /// nfc | rfid
    pub kind: String,
    /// Masada gösterilecek başlık
    pub title: String,
    /// message | url | scene | item
    #[serde(rename = "type")]
    pub entry_type: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Default, Deserialize, PartialEq)]
pub struct TagRegistry {
    #[serde(default)]
    pub tag: Vec<TagEntry>,
}

/// UID normalize: büyük harf, ayraç yok — "04:a3-2b" == "04A32B"
pub fn normalize_uid(uid: &str) -> String {
    uid.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

impl TagRegistry {
    pub fn from_toml(text: &str) -> Result<Self, TagError> {
        toml::from_str(text).map_err(|e| TagError::Parse(e.to_string()))
    }

    pub fn load(path: &Path) -> Result<Self, TagError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| TagError::Io(format!("{}: {e}", path.display())))?;
        Self::from_toml(&text)
    }

    /// UID ile ara (normalize edilmiş karşılaştırma).
    pub fn lookup(&self, uid: &str) -> Option<&TagEntry> {
        let want = normalize_uid(uid);
        self.tag.iter().find(|t| normalize_uid(&t.uid) == want)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[[tag]]
uid = "04:A3:2B:9F"
kind = "nfc"
title = "Gizemli Mektup"
type = "message"
content = "Kapı seni bekliyor. Gece yarısı gel."

[[tag]]
uid = "0A1B2C3D"
kind = "rfid"
title = "Eski Anahtar"
type = "item"
content = "Bodrum kapısını açar."
"#;

    #[test]
    fn loads_and_looks_up_normalized_uid() {
        let reg = TagRegistry::from_toml(SAMPLE).expect("toml");
        assert_eq!(reg.tag.len(), 2);
        // büyük harf/ayraç farkı
        let hit = reg.lookup("04a3-2b-9f").expect("bulunmalı");
        assert_eq!(hit.title, "Gizemli Mektup");
        assert_eq!(hit.entry_type, "message");
        let hit2 = reg.lookup("0A:1B:2C:3D").expect("rfid bulunmalı");
        assert_eq!(hit2.kind, "rfid");
    }

    #[test]
    fn missing_uid_returns_none() {
        let reg = TagRegistry::from_toml(SAMPLE).expect("toml");
        assert!(reg.lookup("FFFF0000").is_none());
        assert!(reg.lookup("").is_none());
    }

    #[test]
    fn invalid_toml_is_error() {
        assert!(TagRegistry::from_toml("bozuk [[[").is_err());
    }

    #[test]
    fn normalize_strips_separators_and_case() {
        assert_eq!(normalize_uid("04:a3-2b 9f"), "04A32B9F");
        assert_eq!(normalize_uid(""), "");
    }
}
