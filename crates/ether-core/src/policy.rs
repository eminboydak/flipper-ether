//! RF güvenlik politikası: band profili, yayın onayı, yayın günlüğü.
//!
//! Limit hard-code değil: **varsayılan ISM profili** + lisanslı operatörün
//! kendi band planı (`~/.config/flipper-ether/config.toml`). RX (spektrum /
//! analiz) her zaman sınırsız ve salt-okunurdur.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Varsayılan lisanssız ISM bantları (MHz) — ilk kurulumda açık olan tek profil.
pub const ISM_BANDS: [(f64, f64); 4] = [
    (315.0, 316.0),   // Kuzey Amerika 315 MHz
    (433.05, 434.79), // Avrupa 433.92 MHz
    (868.0, 868.6),   // Avrupa 868 MHz
    (902.0, 928.0),   // Kuzey Amerika 902–928 MHz
];

/// Frekans varsayılan ISM bandında mı?
pub fn is_ism_band(freq_mhz: f64) -> bool {
    ISM_BANDS
        .iter()
        .any(|(lo, hi)| freq_mhz >= *lo && freq_mhz <= *hi)
}

/// Yayın niyeti: frekans + dosya + gerekçe (gerekçe zorunlu — günlüğe yazılır).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TxIntent {
    pub frequency_mhz: f64,
    pub file: PathBuf,
    pub reason: String,
}

/// Frekans bandı profili: varsayılan ISM; lisanslı operatör kendi band
/// planını yapılandırır (amatör telsiz lisansı olanlar için).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BandProfile {
    pub name: String,
    #[serde(default)]
    pub callsign: Option<String>,
    /// (alt_mhz, üst_mhz) aralıkları
    pub bands: Vec<(f64, f64)>,
}

impl Default for BandProfile {
    fn default() -> Self {
        Self {
            name: "ism".into(),
            callsign: None,
            bands: ISM_BANDS.to_vec(),
        }
    }
}

impl BandProfile {
    pub fn allows(&self, freq_mhz: f64) -> bool {
        self.bands
            .iter()
            .any(|(lo, hi)| freq_mhz >= *lo && freq_mhz <= *hi)
    }

    /// Yapılandırma yolu: `~/.config/flipper-ether/config.toml`
    pub fn config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".config/flipper-ether/config.toml")
    }

    /// Yapılandırmayı yükle; dosya yoksa ISM varsayılanı.
    pub fn load() -> Result<Self, ProfileError> {
        let path = Self::config_path();
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| ProfileError::Read(e.to_string()))?;
        let raw: FileProfile =
            toml::from_str(&text).map_err(|e| ProfileError::Parse(e.to_string()))?;
        Ok(Self {
            name: raw.name.unwrap_or_else(|| "custom".into()),
            callsign: raw.callsign,
            bands: raw.bands,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("band profili okunamadı: {0}")]
    Read(String),
    #[error("band profili çözümlenemedi: {0}")]
    Parse(String),
}

#[derive(Debug, Deserialize)]
struct FileProfile {
    name: Option<String>,
    callsign: Option<String>,
    bands: Vec<(f64, f64)>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum PolicyError {
    #[error("frekans {freq_mhz} MHz, '{profile}' band profilinde izinli değil — yayın reddedildi")]
    FrequencyNotAllowed { freq_mhz: f64, profile: String },
    #[error("yayın onayı gerekli (--confirm / confirm=true)")]
    ConfirmationRequired,
    #[error("yayın gerekçesi boş — log için reason zorunlu")]
    ReasonRequired,
}

/// Yayın yetkilendirmesi: band profili → gerekçe → onay.
/// Geçerse cihaz katmanı (flipper-rpc) devreye girer.
pub fn authorize(
    intent: &TxIntent,
    confirmed: bool,
    profile: &BandProfile,
) -> Result<(), PolicyError> {
    if !profile.allows(intent.frequency_mhz) {
        return Err(PolicyError::FrequencyNotAllowed {
            freq_mhz: intent.frequency_mhz,
            profile: profile.name.clone(),
        });
    }
    if intent.reason.trim().is_empty() {
        return Err(PolicyError::ReasonRequired);
    }
    if !confirmed {
        return Err(PolicyError::ConfirmationRequired);
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub frequency_mhz: f64,
    pub file: String,
    pub reason: String,
    pub profile: String,
    #[serde(default)]
    pub callsign: Option<String>,
}

/// Basit yayın günlüğü (MVP: bellek içi; kalıcı katman ileride — host'ta, cihazda değil).
#[derive(Debug, Default)]
pub struct TransmissionLog {
    entries: Vec<LogEntry>,
}

impl TransmissionLog {
    pub fn record(&mut self, intent: &TxIntent, profile: &BandProfile) {
        self.entries.push(LogEntry {
            frequency_mhz: intent.frequency_mhz,
            file: intent.file.display().to_string(),
            reason: intent.reason.clone(),
            profile: profile.name.clone(),
            callsign: profile.callsign.clone(),
        });
    }

    pub fn entries(&self) -> &[LogEntry] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intent(freq: f64, reason: &str) -> TxIntent {
        TxIntent {
            frequency_mhz: freq,
            file: PathBuf::from("/ext/subghz/test.sub"),
            reason: reason.to_string(),
        }
    }

    #[test]
    fn default_ism_bands_pass() {
        let p = BandProfile::default();
        assert!(p.allows(433.92));
        assert!(p.allows(868.3));
        assert!(p.allows(915.0));
        assert!(p.allows(315.0));
        assert!(!p.allows(145.5));
    }

    #[test]
    fn licensed_profile_extends_bands() {
        let p = BandProfile {
            name: "licensed".into(),
            callsign: Some("TA0ABC".into()),
            bands: vec![(144.0, 146.0), (430.0, 440.0)],
        };
        assert!(p.allows(145.5));
        // 868 ISM'de ama kendi band planında değil → hâlâ kapalı
        assert!(!p.allows(868.3));
    }

    #[test]
    fn authorize_needs_profile_reason_confirm() {
        let ism = BandProfile::default();
        let ok = intent(433.92, "props test");
        assert_eq!(authorize(&ok, true, &ism), Ok(()));
        assert_eq!(
            authorize(&ok, false, &ism),
            Err(PolicyError::ConfirmationRequired)
        );
        let no_reason = intent(433.92, "  ");
        assert_eq!(
            authorize(&no_reason, true, &ism),
            Err(PolicyError::ReasonRequired)
        );
        let bad = intent(145.5, "test");
        assert_eq!(
            authorize(&bad, true, &ism),
            Err(PolicyError::FrequencyNotAllowed {
                freq_mhz: 145.5,
                profile: "ism".into()
            })
        );
        // Lisanslı profilde aynı frekans geçer
        let licensed = BandProfile {
            name: "licensed".into(),
            callsign: Some("TA0ABC".into()),
            bands: vec![(144.0, 146.0)],
        };
        assert_eq!(authorize(&bad, true, &licensed), Ok(()));
    }

    #[test]
    fn log_records_profile_and_callsign() {
        let mut log = TransmissionLog::default();
        let p = BandProfile {
            name: "licensed".into(),
            callsign: Some("TA0ABC".into()),
            bands: vec![(144.0, 146.0)],
        };
        log.record(&intent(145.5, "ilk test"), &p);
        assert_eq!(log.entries().len(), 1);
        assert_eq!(log.entries()[0].callsign.as_deref(), Some("TA0ABC"));
    }
}
