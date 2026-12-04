//! ether-web — flipper-ether masa paneli (localhost web arayüzü).
//!
//! Tek süreç: panel HTML + JSON API + cihaz erişimi. Cihaz portu münhasır —
//! tüm cihaz işleri `dev` kilidi altında serialleşir; durum sorgusu
//! `try_lock` ile "meşgul" döner (TX sırasında bloklanmaz).
//! Güvenlik: yalnız127.0.0.1'e bağlanır; TX için sunucu tarafında band
//! politikası + gerekçe + onay zorunludur.

use axum::{
    extract::State,
    http::StatusCode,
    response::Html,
    routing::{get, post},
    Json, Router,
};
use ether_core::{
    authorize, cli_tx_error, cli_transmit_with, content_frequency_hz, generate_raw, list_ports,
    BandProfile, Pattern, Session, TxIntent, GEN_PATH,
};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
struct AppState {
    /// Seri port münhasırlığı — her cihaz işlemi bu kilidi taşır.
    dev: Arc<Mutex<()>>,
    log: Arc<Mutex<Vec<LogEntry>>>,
}

#[derive(Clone, Serialize)]
struct LogEntry {
    epoch_secs: u64,
    kind: String,
    detail: String,
    ok: bool,
}

#[derive(Serialize)]
struct ProfileInfo {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    callsign: Option<String>,
    bands: Vec<(f64, f64)>,
}

#[derive(Serialize)]
struct Status {
    profile: ProfileInfo,
    ports: Vec<String>,
    ping_ok: Option<bool>,
    busy: bool,
}

#[derive(Deserialize)]
struct TxGenReq {
    pattern: String,
    #[serde(default = "default_freq")]
    freq: f64,
    reason: String,
    #[serde(default)]
    confirm: bool,
    duration_ms: Option<u64>,
    /// Tekar sayısı (None = cihaz defaultu10)
    repeat: Option<u32>,
}

fn default_freq() -> f64 {
    433.92
}

#[derive(Deserialize)]
struct SendReq {
    /// Cihazdaki dosya: /ext/ether/... veya /ext/subghz/...
    file: String,
    reason: String,
    #[serde(default)]
    confirm: bool,
    /// Tekar sayısı (None = cihaz defaultu10)
    repeat: Option<u32>,
}

#[derive(Serialize)]
struct TxResult {
    ok: bool,
    message: String,
}

fn profile_info(p: &BandProfile) -> ProfileInfo {
    ProfileInfo {
        name: p.name.clone(),
        callsign: p.callsign.clone(),
        bands: p.bands.clone(),
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Günlüğe girecek kısa çıktı özeti (tek satır,240 karakter sınırı).
fn snippet(s: &str) -> String {
    let joined = s
        .replace('\r', "\n")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    let t: String = joined.chars().take(240).collect();
    if joined.chars().count() > 240 {
        format!("{t}…")
    } else {
        t
    }
}

fn first_port() -> Result<String, String> {
    list_ports()
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .ok_or_else(|| "Flipper bağlı değil".to_string())
}

fn push_log(st: &AppState, kind: &str, detail: String, ok: bool) {
    if let Ok(mut log) = st.log.lock() {
        log.push(LogEntry {
            epoch_secs: now_secs(),
            kind: kind.to_string(),
            detail,
            ok,
        });
        if log.len() > 200 {
            let excess = log.len() - 200;
            log.drain(0..excess);
        }
    }
}

async fn index() -> Html<&'static str> {
    Html(include_str!("panel.html"))
}

async fn status(State(st): State<AppState>) -> Json<Status> {
    let profile = BandProfile::load().unwrap_or_default();
    let dev = st.dev.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _g = dev.try_lock().ok()?;
        let ports = list_ports().unwrap_or_default();
        let ping_ok = if ports.is_empty() {
            None
        } else {
            Some(Session::open_first().map(|mut s| s.ping().is_ok()).unwrap_or(false))
        };
        Some((ports, ping_ok))
    })
    .await
    .unwrap_or(None);

    match result {
        Some((ports, ping_ok)) => Json(Status {
            profile: profile_info(&profile),
            ports,
            ping_ok,
            busy: false,
        }),
        None => Json(Status {
            profile: profile_info(&profile),
            ports: vec![],
            ping_ok: None,
            busy: true,
        }),
    }
}

async fn get_log(State(st): State<AppState>) -> Json<Vec<LogEntry>> {
    let entries = st
        .log
        .lock()
        .map(|log| log.iter().rev().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    Json(entries)
}

async fn list_files(
    State(st): State<AppState>,
) -> Result<Json<Vec<String>>, (StatusCode, String)> {
    let dev = st.dev.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _g = dev.lock().map_err(|e| e.to_string())?;
        let mut session = Session::open_first().map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for dir in ["/ext/ether", "/ext/subghz"] {
            let entries = session.list_dir(dir).map_err(|e| e.to_string())?;
            for e in entries {
                // list_dir gösterim formatı: "ad (123 B)" — gönderim için adı ayır
                let name = e.split("  (").next().unwrap_or(&e).to_string();
                if !name.ends_with('/') {
                    out.push(format!("{dir}/{name}"));
                }
            }
        }
        Ok::<Vec<String>, String>(out)
    })
    .await;

    match result {
        Ok(Ok(files)) => Ok(Json(files)),
        Ok(Err(e)) => Err((StatusCode::INTERNAL_SERVER_ERROR, e)),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    }
}

async fn tx_gen(State(st): State<AppState>, Json(req): Json<TxGenReq>) -> Json<TxResult> {
    let detail = format!("{} · {}", req.pattern, req.reason);
    let freq = req.freq;
    let confirm = req.confirm;
    let duration = req.duration_ms.unwrap_or(1500);
    let repeat = req.repeat.unwrap_or(10);
    let pattern_str = req.pattern.clone();
    let reason = req.reason.clone();
    let dev = st.dev.clone();
    let outcome = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let _g = dev.lock().map_err(|e| e.to_string())?;
        let profile = BandProfile::load().map_err(|e| e.to_string())?;
        let pattern = Pattern::parse(&pattern_str)?;
        let freq_hz = (freq * 1_000_000.0).round() as u64;
        let intent = TxIntent {
            frequency_mhz: freq,
            file: GEN_PATH.into(),
            reason,
        };
        authorize(&intent, confirm, &profile).map_err(|e| e.to_string())?;
        let content = generate_raw(pattern, freq_hz, duration);
        let port = first_port()?;
        {
            let mut session = Session::open(&port).map_err(|e| e.to_string())?;
            session.write_file(GEN_PATH, &content).map_err(|e| e.to_string())?;
        }
        let wait = duration * repeat as u64 + 1200;
        // repeat + device (0 = dahili CC1101) birlikte verilmeli — tek başına "illegal option".
        let cmd = format!("subghz tx_from_file {GEN_PATH} {repeat} 0");
        let out = cli_transmit_with(&port, &cmd, wait).map_err(|e| e.to_string())?;
        if let Some(err) = cli_tx_error(&out) {
            return Err(err);
        }
        Ok(format!(
            "{GEN_PATH} yazıldı ({} B) · {:.3} MHz · {pattern:?} · {repeat}×\n{}",
            content.len(),
            freq,
            out.trim()
        ))
    })
    .await;

    match outcome {
        Ok(Ok(message)) => {
            push_log(
                &st,
                "tx-gen",
                format!("{detail} · {}", snippet(&message)),
                true,
            );
            Json(TxResult { ok: true, message })
        }
        Ok(Err(e)) => {
            push_log(&st, "tx-gen", format!("HATA: {e}"), false);
            Json(TxResult { ok: false, message: e })
        }
        Err(join) => {
            let e = join.to_string();
            push_log(&st, "tx-gen", format!("HATA: {e}"), false);
            Json(TxResult { ok: false, message: e })
        }
    }
}

async fn send_file(State(st): State<AppState>, Json(req): Json<SendReq>) -> Json<TxResult> {
    if !(req.file.starts_with("/ext/ether/") || req.file.starts_with("/ext/subghz/")) {
        return Json(TxResult {
            ok: false,
            message: format!("reddedildi: {} — yalnız /ext/ether/ veya /ext/subghz/", req.file),
        });
    }
    let dev = st.dev.clone();
    let file = req.file.clone();
    let reason = req.reason.clone();
    let confirm = req.confirm;
    let repeat = req.repeat.unwrap_or(10);
    let outcome = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let _g = dev.lock().map_err(|e| e.to_string())?;
        let profile = BandProfile::load().map_err(|e| e.to_string())?;
        let port = first_port()?;
        let content = {
            let mut session = Session::open(&port).map_err(|e| e.to_string())?;
            session
                .read_file_to_string(&file)
                .map_err(|e| e.to_string())?
        };
        let freq_hz = content_frequency_hz(&content)
            .ok_or_else(|| format!("{file}: 'Frequency:' satırı yok"))?;
        let intent = TxIntent {
            frequency_mhz: freq_hz as f64 / 1_000_000.0,
            file: file.clone().into(),
            reason: reason.clone(),
        };
        authorize(&intent, confirm, &profile).map_err(|e| e.to_string())?;
        let dur = content
            .lines()
            .find(|l| l.starts_with("RAW_Data: "))
            .map(|l| {
                l.trim_start_matches("RAW_Data: ")
                    .split_whitespace()
                    .filter_map(|n| n.parse::<i64>().ok())
                    .map(|n| n.unsigned_abs())
                    .sum::<u64>()
                    / 1000
            })
            .unwrap_or(1000);
        let wait = dur * repeat as u64 + 1500;
        let cmd = format!("subghz tx_from_file {file} {repeat} 0");
        let out = cli_transmit_with(&port, &cmd, wait).map_err(|e| e.to_string())?;
        if let Some(err) = cli_tx_error(&out) {
            return Err(err);
        }
        Ok(format!("{file} · {freq_hz} Hz · {repeat}×\n{}", out.trim()))
    })
    .await;

    match outcome {
        Ok(Ok(message)) => {
            push_log(
                &st,
                "send",
                format!("{} · {} · {}", req.file, req.reason, snippet(&message)),
                true,
            );
            Json(TxResult { ok: true, message })
        }
        Ok(Err(e)) => {
            push_log(&st, "send", format!("HATA: {e}"), false);
            Json(TxResult { ok: false, message: e })
        }
        Err(join) => {
            let e = join.to_string();
            push_log(&st, "send", format!("HATA: {e}"), false);
            Json(TxResult { ok: false, message: e })
        }
    }
}

#[tokio::main]
async fn main() {
    let state = AppState {
        dev: Arc::new(Mutex::new(())),
        log: Arc::new(Mutex::new(Vec::new())),
    };

    let app = Router::new()
        .route("/", get(index))
        .route("/api/status", get(status))
        .route("/api/log", get(get_log))
        .route("/api/files", get(list_files))
        .route("/api/tx-gen", post(tx_gen))
        .route("/api/send", post(send_file))
        .with_state(state);

    let addr = "127.0.0.1:7420";
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("panel adresine bağlanılamadı");
    println!("ether-web panel: http://{addr}");
    axum::serve(listener, app).await.expect("sunucu hatası");
}
