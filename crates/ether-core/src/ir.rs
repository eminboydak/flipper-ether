//! Flipper `.ir` dosya ayrıştırıcı — IR TX (Yol A: `ir tx <proto> <addr> <cmd>`)
//! için host tarafı parse. Donanımsız saf mantık; format: research.md §3.

use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum IrParseError {
    #[error("dosyada 'Filetype:' satırı yok")]
    MissingFiletype,
    #[error("bilinmeyen filetype: {0}")]
    UnknownFiletype(String),
    #[error("eksik alan: {0}")]
    MissingField(&'static str),
}

/// Tek komutlu IR dosyası (ör. TV güç düğmesi).
#[derive(Debug, Clone, PartialEq)]
pub struct IrCommand {
    pub name: String,
    pub protocol: String,
    pub address: String,
    pub command: String,
}

/// RAW IR dosyası (mikrosaniye zamanlamalar).
#[derive(Debug, Clone, PartialEq)]
pub struct IrRaw {
    pub name: String,
    pub frequency: u32,
    pub duty_cycle: f32,
    pub data: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrFile {
    Single(IrCommand),
    Raw(IrRaw),
}

fn field<'a>(lines: &'a [&'a str], key: &str) -> Option<&'a str> {
    let prefix = format!("{key}: ");
    lines.iter().find_map(|l| l.strip_prefix(&prefix))
}

/// `.ir` içeriğini ayrıştır (tek komut ya da RAW).
pub fn parse_ir(content: &str) -> Result<IrFile, IrParseError> {
    let lines: Vec<&str> = content.lines().collect();
    let filetype = field(&lines, "Filetype").ok_or(IrParseError::MissingFiletype)?;
    let name = field(&lines, "Name").unwrap_or("adsız").to_string();

    match filetype.trim() {
        "Infrared" => {
            let protocol = field(&lines, "Protocol")
                .ok_or(IrParseError::MissingField("Protocol"))?
                .trim()
                .to_string();
            let address = field(&lines, "Address")
                .ok_or(IrParseError::MissingField("Address"))?
                .trim()
                .to_string();
            let command = field(&lines, "Command")
                .ok_or(IrParseError::MissingField("Command"))?
                .trim()
                .to_string();
            Ok(IrFile::Single(IrCommand {
                name,
                protocol,
                address,
                command,
            }))
        }
        "Infrared RAW" => {
            let frequency = field(&lines, "Frequency")
                .ok_or(IrParseError::MissingField("Frequency"))?
                .trim()
                .parse::<u32>()
                .map_err(|_| IrParseError::MissingField("Frequency"))?;
            let duty_cycle = field(&lines, "Duty Cycle")
                .ok_or(IrParseError::MissingField("Duty Cycle"))?
                .trim()
                .parse::<f32>()
                .map_err(|_| IrParseError::MissingField("Duty Cycle"))?;
            let data_line =
                field(&lines, "RAW_Data").ok_or(IrParseError::MissingField("RAW_Data"))?;
            let data = data_line
                .split_whitespace()
                .map(|n| n.parse::<i64>())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| IrParseError::MissingField("RAW_Data"))?;
            Ok(IrFile::Raw(IrRaw {
                name,
                frequency,
                duty_cycle,
                data,
            }))
        }
        other => Err(IrParseError::UnknownFiletype(other.to_string())),
    }
}

/// Yol A komutu: `ir tx <proto> <addr> <cmd>`
pub fn to_tx_command(file: &IrFile) -> Option<String> {
    match file {
        IrFile::Single(c) => Some(format!("ir tx {} {} {}", c.protocol, c.address, c.command)),
        IrFile::Raw(_) => None, // RAW için `ir tx RAW …` ayrı yol — şimdilik yok say
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINGLE: &str =
        "Filetype: Infrared\nName: TV Power\nProtocol: NECext\nAddress: 0x04FB\nCommand: 0x02FD\n";
    const RAW: &str = "Filetype: Infrared RAW\nName: Noise\nFrequency: 38000\nDuty Cycle: 0.333333\nRAW_Data: 9000 -4500 500 -500\n";

    #[test]
    fn parses_single_command() {
        let f = parse_ir(SINGLE).expect("tek komut");
        assert_eq!(
            f,
            IrFile::Single(IrCommand {
                name: "TV Power".into(),
                protocol: "NECext".into(),
                address: "0x04FB".into(),
                command: "0x02FD".into(),
            })
        );
        assert_eq!(to_tx_command(&f).unwrap(), "ir tx NECext 0x04FB 0x02FD");
    }

    #[test]
    fn parses_raw() {
        let f = parse_ir(RAW).expect("raw");
        match f {
            IrFile::Raw(r) => {
                assert_eq!(r.frequency, 38000);
                assert!((r.duty_cycle - 0.333333).abs() < 1e-6);
                assert_eq!(r.data, vec![9000, -4500, 500, -500]);
            }
            other => panic!("raw bekleniyordu: {other:?}"),
        }
        assert!(to_tx_command(&parse_ir(RAW).unwrap()).is_none());
    }

    #[test]
    fn errors() {
        assert_eq!(parse_ir("bozuk dosya"), Err(IrParseError::MissingFiletype));
        assert_eq!(
            parse_ir("Filetype: Bilinmeyen\nName: x"),
            Err(IrParseError::UnknownFiletype("Bilinmeyen".into()))
        );
        assert_eq!(
            parse_ir("Filetype: Infrared\nName: x\nProtocol: NECext\n"),
            Err(IrParseError::MissingField("Address"))
        );
    }
}
