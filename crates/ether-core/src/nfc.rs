//! Flipper `.nfc` dosya meta ayrıştırıcı — `nfc dump` çıktısından
//! UID + kart tipi çıkarımı. Donanımsız saf mantık; akış: research.md §1.

use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum NfcParseError {
    #[error(".nfc dosyasında uid alanı yok")]
    MissingUid,
    #[error(".nfc dosyasında <Nfc> öğesi yok")]
    MissingNfcElement,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NfcCard {
    pub uid: String,
    /// ör. "Mifare Classic", "Ultralight" — yoksa "bilinmiyor"
    pub card_type: String,
}

/// Belgeden `<Nfc ...>` öğesinin özniteliklerini çıkar.
fn nfc_attrs(content: &str) -> Option<&str> {
    let start = content.find("<Nfc")?;
    let rest = &content[start..];
    let end = rest.find('>')?;
    Some(&rest[..end])
}

fn attr(segment: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let s = segment.find(&needle)? + needle.len();
    let e = segment[s..].find('"')? + s;
    Some(segment[s..e].to_string())
}

/// `.nfc` içeriğinden UID ve kart tipini çıkar.
pub fn parse_nfc_meta(content: &str) -> Result<NfcCard, NfcParseError> {
    let segment = nfc_attrs(content).ok_or(NfcParseError::MissingNfcElement)?;
    let uid = attr(segment, "uid").ok_or(NfcParseError::MissingUid)?;
    let card_type = attr(segment, "type").unwrap_or_else(|| "bilinmiyor".into());
    Ok(NfcCard { uid, card_type })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<NFCXML>
<Nfc type="Mifare Classic" uid="04:A3:2B:9F:1C:80:00">
<Data size="72" SAK="08" ATQA="0004">
<Block idx="0">0000000000000000FFFFFFFFFFFF</Block>
</Data>
</Nfc>
</NFCXML>
"#;

    #[test]
    fn extracts_uid_and_type() {
        let card = parse_nfc_meta(FIXTURE).expect("parse");
        assert_eq!(card.uid, "04:A3:2B:9F:1C:80:00");
        assert_eq!(card.card_type, "Mifare Classic");
    }

    #[test]
    fn missing_uid_is_error() {
        let no_uid = "<Nfc type=\"Ultralight\">";
        assert_eq!(parse_nfc_meta(no_uid), Err(NfcParseError::MissingUid));
        assert_eq!(
            parse_nfc_meta("bozuk"),
            Err(NfcParseError::MissingNfcElement)
        );
    }
}
