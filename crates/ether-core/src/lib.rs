//! flipper-ether core: Flipper bağlantısı + RF güvenlik politikası.
//!
//! Politika hard-code değil: varsayılan ISM profili + lisanslı operatörün
//! kendi band planı (config.toml). RX (spektrum) sınırsız, salt-okunur.

pub mod device;
pub mod ir;
pub mod nfc;
pub mod policy;
pub mod signal;
pub mod tags;

pub use device::{cli_transmit, cli_transmit_with, list_ports, DeviceError, Session};
pub use flipper_rpc::proto::gui::InputKey;
pub use ir::{parse_ir, to_tx_command, IrCommand, IrFile, IrParseError, IrRaw};
pub use nfc::{parse_nfc_meta, NfcCard, NfcParseError};
pub use policy::{
    authorize, is_ism_band, BandProfile, PolicyError, ProfileError, TransmissionLog, TxIntent,
};
pub use signal::{generate_raw, Pattern, GEN_DIR, GEN_PATH, PRESET};
pub use tags::{normalize_uid, TagEntry, TagError, TagRegistry};
