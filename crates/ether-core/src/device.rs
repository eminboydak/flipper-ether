//! Cihaz bağlantısı: `flipper-rpc` seri transport sarmalayıcısı.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("port listesi alınamadı: {0}")]
    List(String),
}

/// Bağlı Flipper portlarını listele (USB seri).
///
/// MVP kapsamı: port keşfi. TX/spektrum/IR işlemleri `flipper-rpc`
/// `SerialRpcTransport` ile bir sonraki adımda gelir.
pub fn list_ports() -> Result<Vec<String>, DeviceError> {
    let ports = flipper_rpc::transport::serial::list_flipper_ports()
        .map_err(|e| DeviceError::List(e.to_string()))?;
    Ok(ports.into_iter().map(|p| p.port_name).collect())
}
