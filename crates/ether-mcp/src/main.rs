//! ether-mcp — Flipper Zero için MCP sunucusu (rmcp, stdio transport).
//!
//! Araçlar ether-core politikasından geçer: aktif band profili (ISM veya
//! lisanslı operatörün kendi planı) + gerekçe + onay. Cihazdaki içerik
//! salt-okunurdur; silme/yeniden adlandırma aracı yoktur.
//!
//! İletim yolu CLI ile aynı ve donanımda kanıtlanmış: RPC oturumu dosyayı
//! yerinde okur/yazar → oturum düşer (port münhasır) → metin CLI
//! `subghz tx_from_file <path>`. Sunucu bilinçli olarak **durumsuzdur**:
//! `EtherServer` üzerinde açık `Session` tutulmaz.

use ether_core::{
    authorize, cli_transmit, generate_raw, list_ports, BandProfile, Pattern, Session, TxIntent,
    GEN_PATH,
};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, InitializeResult, ServerCapabilities};
use rmcp::{tool, tool_handler, tool_router, ServerHandler, ServiceExt};
use schemars::JsonSchema;
use serde::Deserialize;

/// TX için CLI bekleme süresi: ~1,2 s açılış + dosya süresi tahmini.
const TX_WAIT_MS: u64 = 2500;
/// Frekans eşitlik toleransı (MHz) — istemci ile dosya arasındaki maks. sapma.
const FREQ_TOLERANCE_MHZ: f64 = 0.001;

#[derive(Debug, Deserialize, JsonSchema)]
struct TxRawParams {
    /// Frekans (MHz) — aktif band profilinde olmalı ve dosyadaki Frequency ile
    /// 0.001 MHz toleransta eşleşmeli (dosya kaynağıdır)
    freq_mhz: f64,
    /// Cihazdaki RAW dosya yolu (örn. /ext/subghz/etkin.sub) — yalnız
    /// /ext/subghz/ veya /ext/ether/ altında olabilir, yerinde okunur
    file: String,
    /// Yayın gerekçesi (log'a yazılır, zorunlu)
    reason: String,
    /// Yayını onayla (politika gereği zorunlu)
    #[serde(default)]
    confirm: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct TxGenParams {
    /// Desen: "noise" (parazit) | "pulse" (nabız)
    pattern: String,
    /// Frekans (MHz) — aktif band profilinde olmalı
    freq_mhz: f64,
    /// Yayın gerekçesi (log'a yazılır, zorunlu)
    reason: String,
    /// Yayını onayla (politika gereği zorunlu)
    #[serde(default)]
    confirm: bool,
    /// Sinyal süresi (ms) — varsayılan 1500
    #[serde(default)]
    duration_ms: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct IrParams {
    /// Cihazdaki IR dosya yolu (örn. /ext/infrared/TV.ir) — yerinde okunur
    file: String,
}

/// TX için izinli dosya yolları: yalnız okuma yapılan dizinler + yazma izinli
/// `/ext/ether/` (üretilen sinyaller).
fn check_tx_path(path: &str) -> Result<(), String> {
    if path.starts_with("/ext/subghz/") || path.starts_with("/ext/ether/") {
        Ok(())
    } else {
        Err(format!(
            "dosya yolu reddedildi: {path} — yalnız /ext/subghz/ veya /ext/ether/ altından yayınlanır"
        ))
    }
}

/// Dosya içeriğinden frekansı oku (Hz → MHz). Dosyanın kendisi kaynaktır.
fn frequency_from_content(content: &str) -> Result<f64, String> {
    content
        .lines()
        .find_map(|l| {
            l.strip_prefix("Frequency: ")
                .and_then(|v| v.trim().parse::<u64>().ok())
        })
        .map(|hz| hz as f64 / 1_000_000.0)
        .ok_or_else(|| "dosyada 'Frequency:' satırı bulunamadı".to_string())
}

/// İlk bağlı Flipper portu.
fn first_port() -> Result<String, String> {
    let ports = list_ports().map_err(|e| format!("port taraması hatası: {e}"))?;
    ports
        .into_iter()
        .next()
        .ok_or_else(|| "Flipper bağlı değil".to_string())
}

#[derive(Clone)]
pub struct EtherServer {
    tool_router: ToolRouter<Self>,
    profile: BandProfile,
}

#[tool_router]
impl EtherServer {
    pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
            profile: BandProfile::load().unwrap_or_default(),
        }
    }

    #[tool(description = "Flipper bağlı mı? Portları ve aktif band profilini listeler (salt okunur).")]
    fn flipper_status(&self) -> String {
        let ports = match list_ports() {
            Ok(p) if p.is_empty() => "Flipper bağlı değil.".to_string(),
            Ok(p) => format!("Portlar: {}", p.join(", ")),
            Err(e) => format!("Hata: {e}"),
        };
        format!(
            "{ports} | Aktif band profili: {} ({} bant){}",
            self.profile.name,
            self.profile.bands.len(),
            self.profile
                .callsign
                .as_ref()
                .map(|c| format!(" · çağrı kodu: {c}"))
                .unwrap_or_default()
        )
    }

    #[tool(
        description = "Aktif band profilinde RAW dosyası yayınla — frekans DOSYADAN okunur, \
        RPC oturumu kapatılıp metin CLI (subghz tx_from_file) ile gönderilir. \
        reason zorunlu; confirm=true ile yayınlar."
    )]
    fn flipper_tx_raw(&self, params: Parameters<TxRawParams>) -> String {
        let p = params.0;
        if let Err(e) = check_tx_path(&p.file) {
            return format!("Reddedildi: {e}");
        }
        let port = match first_port() {
            Ok(p) => p,
            Err(e) => return format!("Hata: {e}"),
        };
        // Frekans DOSYADAN okunur; RPC oturumu bu bloğun sonunda düşer ki port
        // metin CLI'ya geçsin (port münhasır).
        let file_freq = {
            let mut session = match Session::open(&port) {
                Ok(s) => s,
                Err(e) => return format!("Hata: {e}"),
            };
            let content = match session.read_file_to_string(&p.file) {
                Ok(c) => c,
                Err(e) => return format!("Dosya okunamadı: {e}"),
            };
            match frequency_from_content(&content) {
                Ok(f) => f,
                Err(e) => return format!("Hata: {e}"),
            }
        };
        if (p.freq_mhz - file_freq).abs() > FREQ_TOLERANCE_MHZ {
            return format!(
                "Reddedildi: freq_mhz {:.3} MHz, dosyadaki Frequency {:.3} MHz ile uyuşmuyor \
                (tolerans {} MHz) — dosya kaynağıdır",
                p.freq_mhz, file_freq, FREQ_TOLERANCE_MHZ
            );
        }
        let intent = TxIntent {
            frequency_mhz: file_freq,
            file: p.file.clone().into(),
            reason: p.reason,
        };
        if let Err(e) = authorize(&intent, p.confirm, &self.profile) {
            return format!("Reddedildi: {e}");
        }
        match cli_transmit(&port, &p.file, TX_WAIT_MS) {
            Ok(out) => format!(
                "Politika geçti (profil: {}) · frekans: {:.3} MHz (dosyadan) · TX: {}",
                self.profile.name,
                file_freq,
                out.trim()
            ),
            Err(e) => format!("TX hatası: {e}"),
        }
    }

    #[tool(
        description = "Üretilmiş sinyali yayınla (dosyasız akış): Mac'te RAW üretilir → \
        /ext/ether/gen.sub → metin CLI (subghz tx_from_file). pattern: noise | pulse. \
        reason zorunlu; confirm=true ile yayınlar."
    )]
    fn flipper_tx_gen(&self, params: Parameters<TxGenParams>) -> String {
        let p = params.0;
        let pattern = match Pattern::parse(&p.pattern) {
            Ok(p) => p,
            Err(e) => return format!("Reddedildi: {e}"),
        };
        let duration_ms = p.duration_ms.unwrap_or(1500);
        let intent = TxIntent {
            frequency_mhz: p.freq_mhz,
            file: GEN_PATH.into(),
            reason: p.reason,
        };
        // Politika, cihaza tek bir yazı bile göndermeden önce geçmeli.
        if let Err(e) = authorize(&intent, p.confirm, &self.profile) {
            return format!("Reddedildi: {e}");
        }
        let freq_hz = (p.freq_mhz * 1_000_000.0).round() as u64;
        let content = generate_raw(pattern, freq_hz, duration_ms);
        let samples = content
            .lines()
            .find(|l| l.starts_with("RAW_Data: "))
            .map(|l| l.split_whitespace().count() - 1)
            .unwrap_or(0);
        let port = match first_port() {
            Ok(p) => p,
            Err(e) => return format!("Hata: {e}"),
        };
        // RPC ile yaz → oturum düşer → port metin CLI'ya geçer.
        {
            let mut session = match Session::open(&port) {
                Ok(s) => s,
                Err(e) => return format!("Hata: {e}"),
            };
            if let Err(e) = session.write_file(GEN_PATH, &content) {
                return format!("Dosya yazılamadı: {e}");
            }
        }
        let header = format!(
            "Politika geçti (profil: {}) · {GEN_PATH} yazıldı ({} B · {samples} örnek · {:.3} MHz · {pattern:?})",
            self.profile.name,
            content.len(),
            p.freq_mhz
        );
        match cli_transmit(&port, GEN_PATH, duration_ms + 1200) {
            Ok(out) => format!("{header} · TX: {}", out.trim()),
            Err(e) => format!("{header} · TX hatası: {e}"),
        }
    }

    #[tool(description = "Canlı spektrum analizi — RX sınırsız, salt okunur (MVP2'de cihaz katmanı).")]
    fn flipper_spectrum(&self) -> String {
        "Spektrum: cihaz katmanı MVP2 (flipper-rpc / freq_analyzer). RX sınırsızdır.".into()
    }

    #[tool(description = "IR dosyası gönder (TV vs.) — dosya cihazda yerinde okunur, salt okunur.")]
    fn flipper_ir_send(&self, params: Parameters<IrParams>) -> String {
        format!(
            "IR: cihaz katmanı MVP2 — {} yerinde okunacak (salt okunur).",
            params.0.file
        )
    }
}

#[tool_handler]
impl ServerHandler for EtherServer {
    fn get_info(&self) -> InitializeResult {
        InitializeResult {
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            server_info: Implementation {
                name: "flipper-ether".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                ..Default::default()
            },
            instructions: Some(format!(
                "RF-safe Flipper Zero control. Active band profile: {} ({} bands). Device content is read-only.",
                self.profile.name,
                self.profile.bands.len()
            )),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequency_parsed_from_device_file_header() {
        let content = "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: 433920000\nPreset: x\n";
        assert_eq!(frequency_from_content(content).unwrap(), 433.92);
    }

    #[test]
    fn frequency_missing_header_is_rejected() {
        let err = frequency_from_content("Filetype: x\nProtocol: RAW\n").unwrap_err();
        assert!(err.contains("Frequency"), "açıklayıcı hata olmalı: {err}");
    }

    #[test]
    fn tx_path_allowlist() {
        assert!(check_tx_path("/ext/subghz/aeb_isik.sub").is_ok());
        assert!(check_tx_path("/ext/ether/gen.sub").is_ok());
        assert!(check_tx_path("/ext/infrared/TV.ir").is_err());
        assert!(check_tx_path("/ext/apps/subghz").is_err());
        assert!(check_tx_path("gen.sub").is_err());
    }

    #[test]
    fn tx_pattern_requires_noise_or_pulse() {
        assert!(Pattern::parse("noise").is_ok());
        assert!(Pattern::parse("Pulse").is_ok());
        assert!(Pattern::parse("carrier").is_err());
    }
}

#[tokio::main]
async fn main() {
    let service = EtherServer::new()
        .serve(rmcp::transport::stdio())
        .await
        .expect("stdio transport başlatılamadı");
    service.waiting().await.expect("bağlantı kapandı");
}
