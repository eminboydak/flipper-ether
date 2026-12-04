//! ether-cli — RF-safe Flipper Zero komut satırı arayüzü.
//!
//! İçerik güvenliği: komutlar salt-okunurdur; cihazdaki dosyalara dokunmaz,
//! silme/yeniden adlandırma işlemi yoktur. Yayın günlüğü host'ta (Mac) tutulur.
//! Band limiti: varsayılan ISM; lisanslı operatör config.toml ile kendi band
//! planını tanımlar.

use clap::{Parser, Subcommand};
use ether_core::{
    authorize, cli_push_and_tx, cli_transmit, cli_transmit_with, cli_tx_error, generate_raw,
    list_ports, BandProfile, InputKey, Pattern, Session, TxIntent, GEN_PATH,
};
use std::time::Duration;

/// İlk bağlı Flipper portu.
fn first_port() -> Result<String, Box<dyn std::error::Error>> {
    list_ports()?.into_iter().next().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "Flipper bağlı değil").into()
    })
}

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
    /// Aktif band profilinde RAW sinyal yayınla — frekans DOSYADAN okunur (salt okunur)
    Tx {
        /// Cihazdaki RAW/Key dosya yolu (örn. /ext/subghz/aeb_isik.sub)
        #[arg(long)]
        file: String,
        /// Yayın gerekçesi (log'a yazılır, zorunlu)
        #[arg(long)]
        reason: String,
        /// Yayını onayla (politika gereği zorunlu)
        #[arg(long)]
        confirm: bool,
        /// Yayın süresi (ms)
        #[arg(long, default_value_t = 2000)]
        duration_ms: u64,
    },
    /// Uygulamada dosya aç — İLETİM YOK, yalnız ekran (güvenli ön test)
    Open {
        /// Cihazdaki dosya yolu
        #[arg(long)]
        file: String,
        /// Uygulama adı (varsayılan: subghz)
        #[arg(long, default_value = "subghz")]
        app: String,
        /// AppStart'a verilecek args (varsayılan: dosya yolu)
        #[arg(long)]
        args: Option<String>,
    },
    /// GUI tuşlarına sırayla bas (kontrol yüzeyi): ör. --keys Down,Ok
    Keys {
        /// Virgülle ayrılmış tuşlar: Up,Down,Left,Right,Ok,Back
        #[arg(long)]
        keys: String,
        /// Tuşlar arası bekleme (ms)
        #[arg(long, default_value_t = 250)]
        gap_ms: u64,
    },
    /// Dosya içeriğini yazdır (salt okunur — başlıkları görmek için)
    Cat {
        /// Cihazdaki dosya yolu
        #[arg(long)]
        file: String,
        /// İlk kaç satır (varsayılan: 12)
        #[arg(long, default_value_t = 12)]
        lines: usize,
    },
    /// Sinyal üret + gönder (dosyasız akış): Mac üretir → /ext/ether/gen.sub → TX
    TxGen {
        /// Desen: noise (parazit) | pulse (nabız)
        #[arg(long, default_value = "noise")]
        pattern: String,
        /// Frekans (MHz) — politika kontrolünden geçer
        #[arg(long, default_value_t = 433.92)]
        freq: f64,
        /// Yayın gerekçesi (log'a yazılır, zorunlu)
        #[arg(long)]
        reason: String,
        /// Yayını onayla (politika gereği zorunlu)
        #[arg(long)]
        confirm: bool,
        /// Sinyal süresi (ms)
        #[arg(long, default_value_t = 1500)]
        duration_ms: u64,
        /// Hedef cihaz yolu (varsayılan: /ext/ether/gen.sub)
        #[arg(long)]
        out: Option<String>,
        /// Yalnız kaydet, gönderme (cihazda elle çalmak için)
        #[arg(long)]
        save: bool,
    },
    /// Yerel .sub dosyasını cihaza yaz ve gönder (prop sesleri hattı)
    TxPush {
        /// Yerel .sub dosya yolu
        #[arg(long)]
        local: String,
        /// Yayın gerekçesi (log'a yazılır, zorunlu)
        #[arg(long)]
        reason: String,
        /// Yayını onayla (politika gereği zorunlu)
        #[arg(long)]
        confirm: bool,
        /// Ek bekleme (ms) — varsayılan: dosya süresi × tekrar + 8000
        #[arg(long)]
        wait_ms: Option<u64>,
        /// Tekrar sayısı (cihazın defaultu 10;1 = tek sefer)
        #[arg(long)]
        repeat: Option<u32>,
    },
    /// Yerel .sub dosyasını cihaza kaydet (gönderme — elle çalmak için)
    Push {
        /// Yerel .sub dosya yolu
        #[arg(long)]
        local: String,
        /// Hedef ad (varsayılan: yerel dosya adı) — /ext/ether/ altına yazılır
        #[arg(long)]
        name: Option<String>,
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
            file,
            reason,
            confirm,
            duration_ms,
        } => {
            let run = || -> Result<(), Box<dyn std::error::Error>> {
                let port = first_port()?;
                // Frekans DOSYADAN okunur; RPC oturumu kapanır ki CLI portu alsın.
                let freq = {
                    let mut session = Session::open(&port)?;
                    let content = session.read_file_to_string(&file)?;
                    let hz: u64 = content
                        .lines()
                        .find_map(|l| {
                            l.strip_prefix("Frequency: ")
                                .and_then(|v| v.trim().parse().ok())
                        })
                        .ok_or_else(|| {
                            std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "dosyada 'Frequency:' satırı bulunamadı",
                            )
                        })?;
                    hz as f64 / 1_000_000.0
                }; // session düşer → port serbest
                let intent = TxIntent {
                    frequency_mhz: freq,
                    file: file.clone().into(),
                    reason,
                };
                authorize(&intent, confirm, &profile)?;
                println!(
                    "Politika geçti — profil: {} · frekans: {:.3} MHz (dosyadan)",
                    profile.name, freq
                );
                let out = cli_transmit(&port, &file, duration_ms + 1200)?;
                println!("TX çıktısı: {}", out.trim());
                Ok(())
            };
            if let Err(e) = run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Command::Open { file, app, args } => {
            let run = || -> Result<(), Box<dyn std::error::Error>> {
                let mut session = Session::open_first()?;
                let args = args.unwrap_or_else(|| file.clone());
                println!("→ AppStart({app}, args={args:?})");
                session.start_app_with_args(&app, &args)?;
                std::thread::sleep(Duration::from_millis(1000));
                println!("→ AppLoadFile({file})");
                session.app_load_file(&file)?;
                std::thread::sleep(Duration::from_millis(600));
                println!("Açıldı (iletişim YOK): {file} — Flipper ekranına bak.");
                Ok(())
            };
            if let Err(e) = run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Command::Keys { keys, gap_ms } => {
            let run = || -> Result<(), Box<dyn std::error::Error>> {
                let mut session = Session::open_first()?;
                for k in keys.split(',').map(|s| s.trim()) {
                    let key = match k {
                        "Up" => InputKey::Up,
                        "Down" => InputKey::Down,
                        "Left" => InputKey::Left,
                        "Right" => InputKey::Right,
                        "Ok" | "OK" | "Enter" => InputKey::Ok,
                        "Back" | "Esc" => InputKey::Back,
                        other => {
                            eprintln!("bilinmeyen tuş: {other} (Up,Down,Left,Right,Ok,Back)");
                            std::process::exit(2);
                        }
                    };
                    session.press_short(key)?;
                    println!("⌨ {k}");
                    std::thread::sleep(Duration::from_millis(gap_ms));
                }
                Ok(())
            };
            if let Err(e) = run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Command::Cat { file, lines } => {
            let run = || -> Result<(), Box<dyn std::error::Error>> {
                let mut session = Session::open_first()?;
                let content = session.read_file_to_string(&file)?;
                for l in content.lines().take(lines) {
                    println!("{l}");
                }
                Ok(())
            };
            if let Err(e) = run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Command::TxGen {
            pattern,
            freq,
            reason,
            confirm,
            duration_ms,
            out,
            save,
        } => {
            let run = || -> Result<(), Box<dyn std::error::Error>> {
                let pattern = Pattern::parse(&pattern)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                let freq_hz = (freq * 1_000_000.0).round() as u64;
                let dest = out.unwrap_or_else(|| GEN_PATH.to_string());
                if !dest.starts_with("/ext/ether/") {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        format!("yazma reddedildi: {dest} — yalnız /ext/ether/ altına yazılır"),
                    )
                    .into());
                }
                let content = generate_raw(pattern, freq_hz, duration_ms);
                let samples = content
                    .lines()
                    .find(|l| l.starts_with("RAW_Data: "))
                    .map(|l| l.split_whitespace().count() - 1)
                    .unwrap_or(0);

                if save {
                    // Yalnız kaydet: RF çıktısı yok, politika gerekmez.
                    let port = first_port()?;
                    let mut session = Session::open(&port)?;
                    session.write_file(&dest, &content)?;
                    println!(
                        "→ {dest} kaydedildi ({} B · {samples} örnek · {:.3} MHz · {pattern:?})",
                        content.len(),
                        freq
                    );
                    return Ok(());
                }

                let intent = TxIntent {
                    frequency_mhz: freq,
                    file: dest.clone().into(),
                    reason,
                };
                authorize(&intent, confirm, &profile)?;
                println!(
                    "Politika geçti — profil: {} · {:.3} MHz · {pattern:?} · {samples} örnek",
                    profile.name, freq
                );
                let port = first_port()?;
                // Tek CLI oturumu: storage write + tx (hızlı tepki).
                let wait = duration_ms + 1200;
                let out = cli_push_and_tx(&port, &dest, &content, None, wait)
                    .map_err(|e| e.to_string())?;
                if let Some(err) = cli_tx_error(&out) {
                    return Err(err.into());
                }
                println!(
                    "{dest} gönderildi · {:.3} MHz · {pattern:?}\n{}",
                    freq,
                    out.trim()
                );
                Ok(())
            };
            if let Err(e) = run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Command::Push { local, name } => {
            let run = || -> Result<(), Box<dyn std::error::Error>> {
                let content = std::fs::read_to_string(&local)?;
                let base = name.unwrap_or_else(|| {
                    std::path::Path::new(&local)
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "sinyal.sub".into())
                });
                // ad basit olmalı: dizin ayracı yok — yalnız dosya adı
                let base = std::path::Path::new(&base)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "sinyal.sub".into());
                let dest = format!("/ext/ether/{base}");
                let port = first_port()?;
                let mut session = Session::open(&port)?;
                session.write_file(&dest, &content)?;
                println!(
                    "→ {dest} kaydedildi ({} B) — elle çalmaya hazır",
                    content.len()
                );
                Ok(())
            };
            if let Err(e) = run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Command::TxPush {
            local,
            reason,
            confirm,
            wait_ms,
            repeat,
        } => {
            let run = || -> Result<(), Box<dyn std::error::Error>> {
                let content = std::fs::read_to_string(&local)?;
                let hz: u64 = content
                    .lines()
                    .find_map(|l| {
                        l.strip_prefix("Frequency: ")
                            .and_then(|v| v.trim().parse().ok())
                    })
                    .ok_or_else(|| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "yerel dosyada 'Frequency:' satırı bulunamadı",
                        )
                    })?;
                let freq = hz as f64 / 1_000_000.0;
                // RAW_Data toplam süresi (µs) — bekleme hesabı için
                let dur_ms: u64 = content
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
                let name = std::path::Path::new(&local)
                    .file_name()
                    .ok_or_else(|| {
                        std::io::Error::new(std::io::ErrorKind::InvalidInput, "geçersiz dosya adı")
                    })?
                    .to_string_lossy()
                    .to_string();
                let dest = format!("/ext/ether/{name}");
                let intent = TxIntent {
                    frequency_mhz: freq,
                    file: dest.clone().into(),
                    reason,
                };
                authorize(&intent, confirm, &profile)?;
                println!(
                    "Politika geçti — profil: {} · {:.3} MHz · sinyal {dur_ms} ms → {dest}",
                    profile.name, freq
                );
                let port = first_port()?;
                {
                    let mut session = Session::open(&port)?;
                    session.write_file(&dest, &content)?;
                }
                println!("→ {dest} yazıldı ({} B)", content.len());
                let wait = wait_ms.unwrap_or(dur_ms * repeat.unwrap_or(10) as u64 + 8000);
                let cmd = match repeat {
                    Some(n) => format!("subghz tx_from_file {dest} {n} 0"),
                    None => format!("subghz tx_from_file {dest}"),
                };
                let out = cli_transmit_with(&port, &cmd, wait)?;
                println!("TX çıktısı: {}", out.trim());
                Ok(())
            };
            if let Err(e) = run() {
                eprintln!("{e}");
                std::process::exit(1);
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
