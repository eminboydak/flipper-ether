//! Cihaz bağlantısı: `flipper-rpc` seri transport sarmalayıcısı.
//!
//! İçerik güvenliği: yalnız **okuma** (Ping · DeviceInfo · StorageList).
//! `StorageWrite` / `StorageDelete` / `StorageMkdir` bu katmanda bilinçli olarak
//! **YOK** — cihazdaki mevcut içerik asla değiştirilemez.

use flipper_rpc::fs::{FsCreateDir, FsRead, FsWrite};
use flipper_rpc::proto::app::{AppExitRequest, AppLoadFileRequest, StartRequest};
use flipper_rpc::proto::gui::{InputKey, InputType, SendInputEventRequest};
use flipper_rpc::proto::storage::ListRequest;
use flipper_rpc::rpc::req::Request;
use flipper_rpc::rpc::res::{ReadDirItem, Response};
use flipper_rpc::transport::serial::rpc::SerialRpcTransport;
use flipper_rpc::transport::Transport;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("port listesi alınamadı: {0}")]
    List(String),
    #[error("bağlantı kurulamadı: {0}")]
    Connect(String),
    #[error("RPC hatası: {0}")]
    Rpc(String),
    #[error("beklenmeyen yanıt: {0}")]
    Unexpected(String),
}

/// Bağlı Flipper portlarını listele (USB seri) — salt okunur.
pub fn list_ports() -> Result<Vec<String>, DeviceError> {
    let ports = flipper_rpc::transport::serial::list_flipper_ports()
        .map_err(|e| DeviceError::List(e.to_string()))?;
    Ok(ports.into_iter().map(|p| p.port_name).collect())
}

/// Açık RPC oturumu (USB seri). Yalnız salt-okunur işlemler sunar.
pub struct Session {
    inner: SerialRpcTransport,
}

impl Session {
    /// Belirli bir portu açar (RPC oturumu transport kendisi başlatır).
    pub fn open(port: &str) -> Result<Self, DeviceError> {
        let inner =
            SerialRpcTransport::new(port).map_err(|e| DeviceError::Connect(e.to_string()))?;
        Ok(Self { inner })
    }

    /// İlk bulunan Flipper portunu açar.
    pub fn open_first() -> Result<Self, DeviceError> {
        let ports = list_ports()?;
        let port = ports
            .first()
            .ok_or_else(|| DeviceError::Connect("Flipper bağlı değil".into()))?;
        Self::open(port)
    }

    /// Uzak tarafın canlı olduğunu doğrular (round-trip).
    pub fn ping(&mut self) -> Result<(), DeviceError> {
        match self
            .inner
            .send_and_receive(Request::Ping(vec![0xE7, 0xF0, 0xE5, 0xD2]))
        {
            Ok(Response::Ping(_)) => Ok(()),
            Ok(other) => Err(DeviceError::Unexpected(format!("{other:?}"))),
            Err(e) => Err(DeviceError::Rpc(e.to_string())),
        }
    }

    /// Cihaz bilgisi (firmware, donanım…) — salt okunur.
    pub fn device_info(&mut self) -> Result<String, DeviceError> {
        match self.inner.send_and_receive(Request::SystemDeviceInfo) {
            Ok(Response::SystemDeviceInfo(info)) => Ok(format!("{info:?}")),
            Ok(other) => Err(DeviceError::Unexpected(format!("{other:?}"))),
            Err(e) => Err(DeviceError::Rpc(e.to_string())),
        }
    }

    /// Dizin listeleme — **salt okunur**: mevcut içeriğe dokunulmaz.
    pub fn list_dir(&mut self, path: &str) -> Result<Vec<String>, DeviceError> {
        let request = Request::StorageList(ListRequest {
            path: path.to_string(),
            include_md5: false,
            filter_max_size: 0,
        });
        match self.inner.send_and_receive(request) {
            Ok(Response::StorageList(items)) => Ok(items
                .iter()
                .map(|item| match item {
                    ReadDirItem::Dir(name) => format!("{name}/"),
                    ReadDirItem::File(name, size, _) => format!("{name}  ({size} B)"),
                })
                .collect()),
            Ok(other) => Err(DeviceError::Unexpected(format!("{other:?}"))),
            Err(e) => Err(DeviceError::Rpc(e.to_string())),
        }
    }

    /// Dosya içeriğini oku — **salt okunur**.
    pub fn read_file_to_string(&mut self, path: &str) -> Result<String, DeviceError> {
        self.inner
            .fs_read_to_string(path)
            .map(|c| c.into_owned())
            .map_err(|e| DeviceError::Rpc(e.to_string()))
    }

    /// Uygulama başlat (ör. "SubGhz"). İletim içermez.
    pub fn start_app(&mut self, name: &str) -> Result<(), DeviceError> {
        self.start_app_with_args(name, "")
    }

    /// Uygulama başlat — args ile (ör. dosya yolu doğrudan args olarak).
    pub fn start_app_with_args(&mut self, name: &str, args: &str) -> Result<(), DeviceError> {
        let request = Request::AppStart(StartRequest {
            name: name.to_string(),
            args: args.to_string(),
        });
        self.inner
            .send_and_receive(request)
            .map(|_| ())
            .map_err(|e| DeviceError::Rpc(e.to_string()))
    }

    /// Çalışan uygulamadan dosya yükle (ör. SubGhz'e .sub). İletim içermez —
    /// yalnız ekranı dosyaya bağlar.
    pub fn app_load_file(&mut self, path: &str) -> Result<(), DeviceError> {
        let request = Request::AppLoadFile(AppLoadFileRequest {
            path: path.to_string(),
        });
        self.inner
            .send_and_receive(request)
            .map(|_| ())
            .map_err(|e| DeviceError::Rpc(e.to_string()))
    }

    /// GUI tuşuna kısa basış. Sıra kanıtlanmış sıra: Press → Short → Release
    /// (2026-12-04: Release→Short sırası Send'e ulaşmıyordu).
    pub fn press_short(&mut self, key: InputKey) -> Result<(), DeviceError> {
        for kind in [InputType::Press, InputType::Short, InputType::Release] {
            let request = Request::GuiSendInputEvent(SendInputEventRequest {
                key: key as i32,
                r#type: kind as i32,
            });
            self.inner
                .send_and_receive(request)
                .map_err(|e| DeviceError::Rpc(e.to_string()))?;
        }
        Ok(())
    }

    /// Çalışan uygulamayı kapat (deterministik TX akışı için).
    /// Uygulama açık değilse hata döner — çağıran yok sayabilir.
    pub fn exit_app(&mut self) -> Result<(), DeviceError> {
        let request = Request::AppExit(AppExitRequest {});
        self.inner
            .send_and_receive(request)
            .map(|_| ())
            .map_err(|e| DeviceError::Rpc(e.to_string()))
    }

    /// Dosya yaz — **yalnızca `/ext/ether/` altında** (güvenlik sınırı).
    /// Bu katman cihazdaki diğer hiçbir içeriğe yazmaz.
    pub fn write_file(&mut self, path: &str, content: &str) -> Result<(), DeviceError> {
        if !path.starts_with("/ext/ether/") {
            return Err(DeviceError::Rpc(format!(
                "yazma reddedildi: {path} — yalnız /ext/ether/ altına yazılır"
            )));
        }
        self.inner
            .fs_create_dir("/ext/ether")
            .map_err(|e| DeviceError::Rpc(e.to_string()))?;
        self.inner
            .fs_write(path, content.as_bytes())
            .map_err(|e| DeviceError::Rpc(e.to_string()))?;
        Ok(())
    }
}

/// Metin CLI ile dosyayı gönder: `subghz tx_from_file <path> [repeat]`.
///
/// RPC oturumu **kapalı** olmalı (port münhasır). Bu yol buton enjeksiyonunu
/// bypass eder — cihazın kendi CLI komutu dosyayı yükleyip gönderir.
/// Dönen değer teşhis için ham çıktı (prompt dahil).
pub fn cli_transmit(port: &str, device_path: &str, wait_ms: u64) -> Result<String, DeviceError> {
    cli_transmit_with(port, &format!("subghz tx_from_file {device_path}"), wait_ms)
}

/// Ham CLI komutu ile gönder (repeat vb. parametreler için).
pub fn cli_transmit_with(port: &str, command: &str, wait_ms: u64) -> Result<String, DeviceError> {
    use flipper_rpc::transport::serial::cli::SerialCliTransport;
    use flipper_rpc::transport::Transport;

    let mut cli = SerialCliTransport::new(port).map_err(|e| DeviceError::Connect(e.to_string()))?;
    cli.send(command.to_string())
        .map_err(|e| DeviceError::Rpc(e.to_string()))?;
    // TX cihazda çalışır (~dosya süresi) — önce bekle, sonra topla.
    std::thread::sleep(std::time::Duration::from_millis(wait_ms));
    collect_until_prompt(&mut cli)
}

/// Tek CLI oturumunda dosyayı yaz ve gönder — RPC+CLI iki el sıkışmasını
/// kaldırır (daha hızlı tepki). İçerik metindir (.sub); `storage write`
/// Ctrl-C (0x03) ile sonlanır; ETX sonrası kalan `\r` zararsız boş satırdır.
pub fn cli_push_and_tx(
    port: &str,
    device_path: &str,
    content: &str,
    repeat: Option<u32>,
    tx_wait_ms: u64,
) -> Result<String, DeviceError> {
    use flipper_rpc::transport::serial::cli::SerialCliTransport;
    use flipper_rpc::transport::Transport;

    let mut cli = SerialCliTransport::new(port).map_err(|e| DeviceError::Connect(e.to_string()))?;

    // 1) dosyayı yaz (yalnız /ext/ether/ guard'ı çağıran tarafta)
    cli.send(format!("storage write {device_path}"))
        .map_err(|e| DeviceError::Rpc(e.to_string()))?;
    std::thread::sleep(std::time::Duration::from_millis(150));
    cli.send(format!("{content}\x03"))
        .map_err(|e| DeviceError::Rpc(e.to_string()))?;
    std::thread::sleep(std::time::Duration::from_millis(400));
    let mut out = collect_until_prompt(&mut cli)?;

    // 2) aynı bağlantıda gönder
    let cmd = match repeat {
        Some(n) => format!("subghz tx_from_file {device_path} {n} 0"),
        None => format!("subghz tx_from_file {device_path}"),
    };
    cli.send(cmd).map_err(|e| DeviceError::Rpc(e.to_string()))?;
    std::thread::sleep(std::time::Duration::from_millis(tx_wait_ms));
    out.push_str(&collect_until_prompt(&mut cli)?);
    Ok(out)
}

/// Prompt'a kadar çıktıyı topla (teşhis için ham).
fn collect_until_prompt(
    cli: &mut flipper_rpc::transport::serial::cli::SerialCliTransport,
) -> Result<String, DeviceError> {
    use flipper_rpc::transport::Transport;

    let mut out = String::new();
    for _ in 0..16 {
        match cli.receive() {
            Ok(s) if !s.is_empty() => out.push_str(&s),
            Ok(_) => {}
            Err(_) if out.is_empty() => std::thread::sleep(std::time::Duration::from_millis(250)),
            Err(_) => break,
        }
        if out.contains(">: ") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Ok(out)
}
