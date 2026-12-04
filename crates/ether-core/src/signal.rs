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
            let mut state: u64 = 0x9E37_79B9_7F4A_7C15; // xorshift64, deterministik
            while now < total_us && data.len() < MAX_SAMPLES {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let pulse = 100 + (state % 500) as u64; // 100–599 µs açık
                let h = pulse.min(total_us - now);
                data.push(h.to_string());
                now += h;
                if now >= total_us || data.len() >= MAX_SAMPLES {
                    break;
                }
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let space = 100 + (state % 700) as u64; // 100–799 µs kapalı
                let l = space.min(total_us - now);
                data.push(format!("-{l}"));
                now += l;
            }
        }
        Pattern::Pulse => {
            // 300 µs açık + 1700 µs kapalı → ~500 Hz düzenli atım
            while now + 2_000 <= total_us && data.len() + 2 <= MAX_SAMPLES {
                data.push("300".to_string());
                data.push("-1700".to_string());
                now += 2_000;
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
        let c = generate_raw(Pattern::Noise, 433_920_000, 50);
        let nums: Vec<i64> = raw_line(&c)
            .split_whitespace()
            .map(|n| n.parse().expect("sayı"))
            .collect();
        assert!(nums.len() > 10);
        assert!(nums[0] > 0, "ilk eleman pulse (+) olmalı");
        for w in nums.windows(2) {
            assert!(
                w[0].signum() != w[1].signum(),
                "işaretler dönüşümlü olmalı: {w:?}"
            );
        }
        let total: u64 = nums.iter().map(|n| n.unsigned_abs()).sum();
        assert!(
            (40_000..=60_000).contains(&total),
            "yaklaşık 50ms olmalı: {total}"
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
        let c = generate_raw(Pattern::Pulse, 433_920_000, 10);
        let nums: Vec<i64> = raw_line(&c)
            .split_whitespace()
            .map(|n| n.parse().expect("sayı"))
            .collect();
        for w in nums.chunks(2) {
            assert_eq!(w, &[300, -1700]);
        }
    }
}
