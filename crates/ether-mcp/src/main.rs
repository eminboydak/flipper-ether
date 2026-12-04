//! ether-mcp — Flipper Zero için MCP sunucusu (rmcp, stdio transport).
//!
//! Araçlar ether-core politikasından geçer: aktif band profili (ISM veya
//! lisanslı operatörün kendi planı) + gerekçe + onay. Cihazdaki içerik
//! salt-okunurdur; silme/yeniden adlandırma aracı yoktur.

use ether_core::{authorize, list_ports, BandProfile, TxIntent};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, InitializeResult, ServerCapabilities};
use rmcp::{tool, tool_handler, tool_router, ServerHandler, ServiceExt};
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Debug, Deserialize, JsonSchema)]
struct TxRawParams {
    /// Frekans (MHz) — aktif band profilinde olmalı
    freq_mhz: f64,
    /// Cihazdaki RAW dosya yolu (örn. /ext/subghz/etkin.sub) — yerinde okunur
    file: String,
    /// Yayın gerekçesi (log'a yazılır, zorunlu)
    reason: String,
    /// Yayını onayla (politika gereği zorunlu)
    #[serde(default)]
    confirm: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct IrParams {
    /// Cihazdaki IR dosya yolu (örn. /ext/infrared/TV.ir) — yerinde okunur
    file: String,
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
        description = "Aktif band profilinde RAW sinyal yayınla (salt okunur — dosya cihazda yerinde okunur). reason zorunlu; confirm=true ile yayınlar."
    )]
    fn flipper_tx_raw(&self, params: Parameters<TxRawParams>) -> String {
        let p = params.0;
        let intent = TxIntent {
            frequency_mhz: p.freq_mhz,
            file: p.file.clone().into(),
            reason: p.reason,
        };
        match authorize(&intent, p.confirm, &self.profile) {
            Ok(()) => format!(
                "Politika geçti (profil: {}) — cihaz katmanı MVP2: {} MHz ← {}",
                self.profile.name, p.freq_mhz, p.file
            ),
            Err(e) => format!("Reddedildi: {e}"),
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

#[tokio::main]
async fn main() {
    let service = EtherServer::new()
        .serve(rmcp::transport::stdio())
        .await
        .expect("stdio transport başlatılamadı");
    service.waiting().await.expect("bağlantı kapandı");
}
