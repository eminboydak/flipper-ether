//! ether-cli — RF-safe Flipper Zero komut satırı arayüzü.
//!
//! İçerik güvenliği: komutlar salt-okunurdur; cihazdaki dosyalara dokunmaz,
//! silme/yeniden adlandırma işlemi yoktur. Yayın günlüğü host'ta (Mac) tutulur.
//! Band limiti: varsayılan ISM; lisanslı operatör config.toml ile kendi band
//! planını tanımlar.

use clap::{Parser, Subcommand};
use ether_core::{authorize, list_ports, BandProfile, Session, TxIntent};

#[derive(Parser)]
#[command(
    name = "ether",
    version,
    about = "Flipper Zero RF-safe signal CLI (read-only on device data; ISM default, licensed profiles supported)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Portları, aktif band profilini ve durumu göster (salt okunur)
    Status,
    /// Aktif band profilinde RAW sinyal yayınla — dosya yerinde okunur (salt okunur)
    Tx {
        /// Frekans (MHz) — aktif band profilinde olmalı
        #[arg(long)]
        freq: f64,
        /// Cihazdaki RAW dosya yolu (örn. /ext/subghz/etkin.sub)
        #[arg(long)]
        file: String,
        /// Yayın gerekçesi (log'a yazılır, zorunlu)
        #[arg(long)]
        reason: String,
        /// Yayını onayla (politika gereği zorunlu)
        #[arg(long)]
        confirm: bool,
    },
    /// Canlı spektrum analizi (RX sınırsız — salt okunur)
    Spectrum,
    /// RPC ping + cihaz bilgisi (gerçek donanım testi — salt okunur)
    Probe {
        /// Port (varsayılan: ilk bulunan Flipper)
        #[arg(long)]
        port: Option<String>,
    },
    /// Cihazdaki bir dizini listele (SALT OKUNUR — içeriğe dokunulmaz)
    Ls {
        /// Yol (varsayılan: /ext/subghz)
        #[arg(long, default_value = "/ext/subghz")]
        path: String,
        /// Port (varsayılan: ilk bulunan Flipper)
        #[arg(long)]
        port: Option<String>,
    },
    /// IR dosyası gönder (TV vs. — dosya yerinde okunur, salt okunur)
    Ir {
        /// Cihazdaki IR dosya yolu (örn. /ext/infrared/TV.ir)
        #[arg(long)]
        file: String,
    },
}

fn print_profile(profile: &BandProfile) {
    println!(
        "Aktif band profili: {} ({} bant){}",
        profile.name,
        profile.bands.len(),
        profile
            .callsign
            .as_ref()
            .map(|c| format!(" · çağrı kodu: {c}"))
            .unwrap_or_default()
    );
    for (lo, hi) in &profile.bands {
        println!("  {lo} – {hi} MHz");
    }
}

fn main() {
    let profile = match BandProfile::load() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("UYARI: {e} — ISM varsayılan profiline düşülüyor.");
            BandProfile::default()
        }
    };

    let cli = Cli::parse();
    match cli.command {
        Command::Status => {
            print_profile(&profile);
            match list_ports() {
                Ok(ports) if ports.is_empty() => println!("Flipper bağlı değil (port bulunamadı)."),
                Ok(ports) => {
                    println!("Bulunan portlar:");
                    for p in ports {
                        println!("  {p}");
                    }
                }
                Err(e) => println!("Port taraması hatası: {e}"),
            }
        }
        Command::Tx {
            freq,
            file,
            reason,
            confirm,
        } => {
            let intent = TxIntent {
                frequency_mhz: freq,
                file: file.clone().into(),
                reason,
            };
            match authorize(&intent, confirm, &profile) {
                Ok(()) => {
                    // MVP2: flipper-rpc SerialRpcTransport → RAW dosyayı yerinde oku,
                    // SubGhz uygulamasını başlat, buton dizisiyle TX'i onayla.
                    println!(
                        "Politika geçti (profil: {}) — cihaz katmanı MVP2: {freq} MHz ← {file}",
                        profile.name
                    );
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Command::Spectrum => {
            // MVP2: freq analyzer uygulaması + ekran görüntüsü (RPC) ya da CLI okuması.
            println!("Spektrum: cihaz katmanı MVP2 (flipper-rpc / freq_analyzer). RX sınırsızdır.");
        }
        Command::Probe { port } => {
            let result = (|| -> Result<(), ether_core::DeviceError> {
                let mut session = match port {
                    Some(p) => Session::open(&p)?,
                    None => Session::open_first()?,
                };
                session.ping()?;
                println!("Ping: OK ✓");
                println!("Cihaz: {}", session.device_info()?);
                Ok(())
            })();
            if let Err(e) = result {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Command::Ls { path, port } => {
            let result = (|| -> Result<Vec<String>, ether_core::DeviceError> {
                let mut session = match port {
                    Some(p) => Session::open(&p)?,
                    None => Session::open_first()?,
                };
                session.list_dir(&path)
            })();
            match result {
                Ok(entries) => {
                    println!("{path} (salt okunur):");
                    for e in entries {
                        println!("  {e}");
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Command::Ir { file } => {
            // MVP2: Infrared uygulamasını dosyayla başlat + buton dizisi (RPC).
            println!("IR: cihaz katmanı MVP2 — {file} yerinde okunacak (salt okunur).");
        }
    }
}
