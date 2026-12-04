//! Metin CLI yanıt parse'ları — donanımsız saf mantık.
//!
//! Kaynak: `docs/research.md` §1–3 + topluluk araçları (pyFlipper,
//! promptzero). Cihaz string'lerinin doğrulanması donanım gelince —
//! ❓ işaretli desenler entegrasyon testinde teyit edilecek.

use thiserror::Error;

/// Ana shell mi, NFC alt-kabuğu mu?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    Main,
    Nfc,
}

/// Çıktıdaki prompt'u sınıflandır (önce alt-kabuk kontrol edilir:
/// "nfc>: " aynı zamana ">: " da içerir).
pub fn classify_prompt(output: &str) -> Option<Prompt> {
    if output.contains("nfc>: ") {
        Some(Prompt::Nfc)
    } else if output.contains(">: ") {
        Some(Prompt::Main)
    } else {
        None
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum FlowError {
    #[error("rfid çıktısında '<protokol> <hex>' satırı bulunamadı")]
    RfidParse,
    #[error("geçersiz hex veri: {0}")]
    RfidHex(String),
}

/// `rfid read` çıktısı: `<Proto> <HEXDATA>` (ör. "EM4100 0A1B2C3D").
#[derive(Debug, Clone, PartialEq)]
pub struct RfidCard {
    pub protocol: String,
    pub hex: String,
}

/// `rfid read` çıktısından kart bilgisini çıkar.
pub fn parse_rfid_read(output: &str) -> Result<RfidCard, FlowError> {
    for line in output.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(proto), Some(hex), None) = (parts.next(), parts.next(), parts.next()) {
            let clean = hex.replace([' ', ':'], "");
            if clean.len() >= 8
                && clean.len() % 2 == 0
                && clean.chars().all(|c| c.is_ascii_hexdigit())
                && proto.chars().any(|c| c.is_ascii_alphabetic())
            {
                return Ok(RfidCard {
                    protocol: proto.to_string(),
                    hex: clean.to_ascii_uppercase(),
                });
            }
        }
    }
    Err(FlowError::RfidParse)
}

/// `nfc dump` sonrası kaydedilen dosya yolunu çıkar (`/ext/nfc/...`).
/// Desen topluluk çıktısından: "Saved to /ext/nfc/dump-YYYY-..." (❓ teyit).
pub fn nfc_dump_saved_path(output: &str) -> Option<String> {
    let idx = output.find("/ext/nfc/")?;
    let rest = &output[idx..];
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '\r')
        .unwrap_or(rest.len());
    Some(rest[..end].trim_end_matches(['.', ')']).to_string())
}

/// `subghz tx_from_file` raporu — gözlemlenen gerçek çıktıdan
/// ("Listening at … Frequency=433920000, Protocol=RAW" + noktalar + prompt).
#[derive(Debug, Clone, PartialEq)]
pub struct TxReport {
    pub frequency_hz: Option<u64>,
    /// Prompt'a dönüldü = komut tamamlandı.
    pub completed: bool,
}

pub fn parse_tx_report(output: &str) -> TxReport {
    let frequency_hz = output
        .split_whitespace()
        .find_map(|tok| tok.strip_prefix("Frequency="))
        .and_then(|v| {
            v.trim_end_matches(|c: char| c == ',' || c == ';')
                .parse::<u64>()
                .ok()
        });
    TxReport {
        frequency_hz,
        completed: classify_prompt(output) == Some(Prompt::Main),
    }
}

/// İçerikten `Frequency:` satırını oku (Hz) — .sub dosyalarının kaynağı.
pub fn content_frequency_hz(content: &str) -> Option<u64> {
    content
        .lines()
        .find_map(|l| l.strip_prefix("Frequency: "))
        .and_then(|v| v.trim().parse::<u64>().ok())
}

/// Bilinen CLI hata işaretlerini yakala — çıktı "başarılı" görünse bile
/// (ör. "illegal option" hatası TX'in hiç başlamadığı anlamına gelir).
pub fn cli_tx_error(output: &str) -> Option<String> {
    for marker in ["illegal option", "usage:", "ERROR_"] {
        if let Some(pos) = output.find(marker) {
            let start = output[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let end = output[pos..]
                .find('\n')
                .map(|i| pos + i)
                .unwrap_or(output.len());
            return Some(output[start..end].trim().to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_tx_error_detects_silent_failures() {
        let bad = "Load_keystore OK\nsubghz tx_from_file:: illegal option -- 1\nusage: subghz tx_from_file: <file> <Repeat> <Device>\n>: ";
        let err = cli_tx_error(bad).expect("yakalanmalı");
        assert!(err.contains("illegal option"));
        let clean = "Listening at /x. Frequency=433920000\n..........\n>: ";
        assert_eq!(cli_tx_error(clean), None);
    }

    #[test]
    fn content_frequency_reads_sub_header() {
        let sub =
            "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: 433920000\nPreset: X\n";
        assert_eq!(content_frequency_hz(sub), Some(433_920_000));
        assert_eq!(content_frequency_hz("Frequency: olmaz\n"), None);
        assert_eq!(content_frequency_hz("satır yok"), None);
    }

    #[test]
    fn prompt_classification_prefers_subshell() {
        // "nfc>: " aynı zamanda ">: " içerir — alt-kabuk kazanır
        let out = "card found\r\nnfc>: ";
        assert_eq!(classify_prompt(out), Some(Prompt::Nfc));
        assert_eq!(classify_prompt("list\r\n>: "), Some(Prompt::Main));
        assert_eq!(classify_prompt("hiç prompt yok"), None);
    }

    #[test]
    fn rfid_read_parses_protocol_and_hex() {
        let out = "EM4100 0A1B2C3D\r\n>: ";
        let card = parse_rfid_read(out).expect("rfid");
        assert_eq!(card.protocol, "EM4100");
        assert_eq!(card.hex, "0A1B2C3D");
        // ayraçlı hex de geçer
        let out2 = "H10301 04:3B:12:AA\r\n>: ";
        let card2 = parse_rfid_read(out2).expect("rfid2");
        assert_eq!(card2.hex, "043B12AA");
    }

    #[test]
    fn rfid_read_rejects_garbage() {
        assert!(parse_rfid_read("bozuk çıktı").is_err());
        assert!(parse_rfid_read(">: ").is_err());
        // tek token / tek haneli hex reddedilir
        assert!(parse_rfid_read("ABC").is_err());
    }

    #[test]
    fn nfc_dump_path_extracted() {
        let out = "Saved to /ext/nfc/dump-2026-12-04_07-30-00.nfc\r\nnfc>: ";
        assert_eq!(
            nfc_dump_saved_path(out),
            Some("/ext/nfc/dump-2026-12-04_07-30-00.nfc".to_string())
        );
        assert_eq!(nfc_dump_saved_path("kart yok\r\nnfc>: "), None);
    }

    #[test]
    fn tx_report_parses_frequency_and_completion() {
        let done = "Listening at /ext/ether/gen.sub. Frequency=433920000, Protocol=RAW\n\nPress CTRL+C to stop\n\n..........\n>: ";
        let rep = parse_tx_report(done);
        assert_eq!(rep.frequency_hz, Some(433_920_000));
        assert!(rep.completed);

        let partial = "Listening at /x.sub. Frequency=433920000, Protocol=RAW\n......";
        let rep2 = parse_tx_report(partial);
        assert_eq!(rep2.frequency_hz, Some(433_920_000));
        assert!(!rep2.completed);
    }
}
