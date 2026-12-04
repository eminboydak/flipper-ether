//! Sinyal üretimi — Mac'te programatik RAW .sub içeriği.
//!
//! Amaç: "dosyayla uğraşmadan canlı his" — desen üretilir, cihaza yazılır,
//! gönderilir. Üretim deterministiktir (test edilebilir); rastgelelik
//! xorshift64 ile sağlanır (ek bağımlılık yok).

/// Cihazda tek yazma izinli dizin (güvenlik sınırı — bkz. device::write_file).
pub const GEN_DIR: &str = "/ext/ether";
/// Üretilen dosyanın yolu — her seferinde aynı dosya ezilir (silme yok).
pub const GEN_PATH: &str = "/ext/ether/gen.sub";
/// Cihazın kendi dosyalarından doğrulanan preset adı (aeb/home dosyalarından).
pub const PRESET: &str = "FuriHalSubGhzPresetOok650Async";
/// Güvenli örnek sınırı — cihaz hafızası için. 17 KB'lık dosya OOM çökertti
/// (2026-12-04 gözlemi); çalışan referans dosya ~4,7 KB ≈ 550 örnek.
pub const MAX_SAMPLES: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    /// Parazit — rastgele kısa pulse/space (gürlü/gürültü)
    Noise,
    /// Nabız — düzenli tekrar (buzz/atım)
    Pulse,
}

impl Pattern {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "noise" => Ok(Self::Noise),
            "pulse" => Ok(Self::Pulse),
            other => Err(format!("bilinmeyen desen: {other} (noise | pulse)")),
        }
    }
}

/// Flipper RAW `.sub` üretimi.
///
/// - `freq_hz`: tam Hz (örn. 433_920_000)
/// - `duration_ms`: sinyalin toplam süresi
/// - `RAW_Data`: işaretli süreler — `+` = taşıyıcı açık (pulse), `−` = kapalı (space)
pub fn generate_raw(pattern: Pattern, freq_hz: u64, duration_ms: u64) -> String {
    let total_us = duration_ms.saturating_mul(1_000);
    let mut data: Vec<String> = Vec::new();
    let mut now = 0u64;

    match pattern {
        Pattern::Noise => {
            // Uzun grain'ler (15–80 ms): hafıza örnek SAYISINA bağlı, süreye
            // değil — mikro-saniyelik grain'ler500 örnek sınırında ~200 ms'ye
            // düşüyordu (duyulmuyordu). Uzun grain'lerle sınır dakikaları doldurur.
            let mut state: u64 = 0x9E37_79B9_7F4A_7C15; // xorshift64, deterministik
            let mut high = true;
            while now < total_us && data.len() < MAX_SAMPLES {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let grain_us = (15 + (state % 66)) * 1000; //15–80 ms
                let dur = grain_us.min(total_us - now);
                data.push(if high {
                    dur.to_string()
                } else {
                    format!("-{dur}")
                });
                now += dur;
                high = !high;
            }
        }
        Pattern::Pulse => {
            // lub-dub döngüsü: +150 −250 +120 −800 ms ≈1.32 sn — nabız hissi.
            const CYCLE: [(u64, bool); 4] = [(150, true), (250, false), (120, true), (800, false)];
            while now < total_us && data.len() < MAX_SAMPLES {
                for (ms, high) in CYCLE {
                    if now >= total_us || data.len() >= MAX_SAMPLES {
                        break;
                    }
                    let dur = (ms * 1000).min(total_us - now);
                    data.push(if high {
                        dur.to_string()
                    } else {
                        format!("-{dur}")
                    });
                    now += dur;
                }
            }
        }
    }

    format!(
        "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: {freq_hz}\nPreset: {PRESET}\nProtocol: RAW\nRAW_Data: {}\n",
        data.join(" ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_line(content: &str) -> String {
        content
            .lines()
            .find(|l| l.starts_with("RAW_Data: "))
            .expect("RAW_Data satırı yok")
            .trim_start_matches("RAW_Data: ")
            .to_string()
    }

    #[test]
    fn header_is_valid_flipper_raw() {
        let c = generate_raw(Pattern::Pulse, 433_920_000, 100);
        assert!(c.starts_with("Filetype: Flipper SubGhz RAW File\n"));
        assert!(c.contains("Frequency: 433920000\n"));
        assert!(c.contains(&format!("Preset: {PRESET}\n")));
        assert!(c.contains("Protocol: RAW\n"));
    }

    #[test]
    fn noise_alternates_signs_and_fills_duration() {
        let c = generate_raw(Pattern::Noise, 433_920_000, 400);
        let nums: Vec<i64> = raw_line(&c)
            .split_whitespace()
            .map(|n| n.parse().expect("sayı"))
            .collect();
        assert!(nums.len() >= 4, "uzun grain bekleniyordu: {}", nums.len());
        assert!(nums[0] > 0, "ilk eleman pulse (+) olmalı");
        for w in nums.windows(2) {
            assert!(
                w[0].signum() != w[1].signum(),
                "işaretler dönüşümlü olmalı: {w:?}"
            );
        }
        let total: u64 = nums.iter().map(|n| n.unsigned_abs()).sum();
        assert!(
            (395_000..=400_000).contains(&total),
            "400ms dolmalı: {total}"
        );
    }

    #[test]
    fn generation_respects_sample_cap() {
        let c = generate_raw(Pattern::Noise, 433_920_000, 60_000); // 60 sn iste
        let count = raw_line(&c).split_whitespace().count();
        assert!(count <= MAX_SAMPLES, "örnek sınırı aşıldı: {count}");
        let c2 = generate_raw(Pattern::Pulse, 433_920_000, 60_000);
        let count2 = raw_line(&c2).split_whitespace().count();
        assert!(count2 <= MAX_SAMPLES, "örnek sınırı aşıldı: {count2}");
    }

    #[test]
    fn pulse_pattern_is_periodic() {
        let c = generate_raw(Pattern::Pulse, 433_920_000, 5000);
        let nums: Vec<i64> = raw_line(&c)
            .split_whitespace()
            .map(|n| n.parse().expect("sayı"))
            .collect();
        assert!(nums.len() <= MAX_SAMPLES);
        assert!(nums[0] > 0);
        // lub-dub döngüsü: +150 −250 +120 −800 ms (µs cinsinden)
        for w in nums.chunks(4).take(3) {
            assert_eq!(w, &[150_000, -250_000, 120_000, -800_000]);
        }
        let total: u64 = nums.iter().map(|n| n.unsigned_abs()).sum();
        assert!(total <= 5_000_000, "süre aşıldı: {total}");
    }
}
