# flipper-ether

Rust CLI + MCP server for the [Flipper Zero] — **RF-safe** signal control for
props, ham radio, and TTRPG tables: sub-GHz RAW transmit (ISM-allowlisted),
live spectrum, IR blasts, NFC prop tags.

> ⚠️ **RF safety is the product.** The firmware may unlock more frequencies;
> this tool deliberately does not. Transmissions are restricted to license-free
> ISM bands, require an explicit confirmation, and are always logged with a
> reason. Licensed-band transmission is only for operators with their own
> license and callsign. Jamming is never supported.

## Workspace

| Crate        | Role                                                                                                                                                                |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ether-core` | Connection helpers (`flipper-rpc`) + **RF safety policy**: ISM allowlist, confirm gate, transmission log + signal generation + parsers (tags / ir / nfc / cli_flow) |
| `ether-cli`  | `ether status \| tx \| tx-gen \| tx-push \| spectrum \| ir \| probe \| ls \| cat \| keys \| open`                                                                   |
| `ether-mcp`  | MCP server (`rmcp`): `flipper_status`, `flipper_tx_raw`, `flipper_tx_gen`, `flipper_spectrum`, `flipper_ir_send`                                                    |
| `ether-web`  | **Masa paneli** (localhost:7420): durum, tx-gen butonları (gerekçe+onay), cihaz dosyaları, yayın günlüğü                                                            |

Stack: `rmcp` (official Rust MCP SDK) · `flipper-rpc` (official protobuf RPC
bindings) · `serialport`/tokio.

## Status

**Working (v0.1, 2026-12-04):** policy core + tests; real-device chain
verified end-to-end — port discovery, RPC ping, read-only `ls`/`cat`,
generated-signal TX, **and direct PC transmission**: host generates RAW →
RPC write to `/ext/ether/` → text-CLI `subghz tx_from_file` → on-air.
Verified by handheld radio (TA5STN). Button-injection path abandoned for TX
(GUI menu navigation unreliable); text CLI is the transmit path.

The MCP server's TX tools are wired to that same real path (not stubs):
`flipper_tx_raw` reads the file over RPC (frequency comes from the file,
`freq_mhz` must match within 0.001 MHz), authorizes, drops the session, then
transmits via text-CLI `subghz tx_from_file`; `flipper_tx_gen` generates a
noise/pulse signal, authorizes, writes it to `/ext/ether/gen.sub` over RPC,
then transmits the same way. The server stays stateless (no session held).

**Web panel (`ether-web`):** `cargo run -p ether-web` → <http://127.0.0.1:7420>
— status (5s auto-refresh), tx-gen buttons with reason + confirm gate, device
file list with send, transmission log. All device access is serialized behind
one mutex (single serial port); status uses try-lock so it reports "busy"
instead of blocking during a TX.

Known notes: RAW files cap at 500 samples (device OOM above ~17 KB; format
limit 1024 elements/line); spectrum + IR chains pending.

## Roadmap

1. **MVP** — CLI (`tx` / `spectrum` / `ir`) + MCP wrapper over USB serial.
2. **On-device app** — "Parazit" GUI app (`flipperzero-rs`, SD-card `.fap`):
   canned signal bank, TX button, spectrum screen — runs standalone on Unleashed.
3. **BLE transport** — wireless control (precedent: `flipwire`).
4. **Table integration** — handheld radio on the same frequency, Mac ambience
   sync (see the chronicle's `props-tech.md`).

## Content safety (device data)

The Flipper's SD card is yours — this tool treats it as **read-only by
default**:

- **No firmware operations** ever (no flash, no wipe) — works on top of
  Unleashed as-is.
- **Read-only by default:** TX / IR / spectrum only _read_ existing files in
  place (`/ext/subghz/`, `/ext/infrared/`) — nothing is moved, renamed, or
  deleted.
- **No delete or rename operations exist** in the CLI or MCP toolset (by
  design).
- **Writes** (later, if ever) go only to a dedicated `/ext/ether/` folder with
  an explicit `--push` flag — existing folders are never touched.
- The transmission log lives on the **host** (your Mac), not the device.

## Safety & legality

- Default allowlist: **315 / 433.92 / 868 / 902–928 MHz (ISM)** only.
- Every TX requires `--confirm` (CLI) or `confirm=true` (MCP) + a reason.
- Every transmission is appended to a local log.
- No jamming, no outside-allowlist transmission — ever.

## License

MIT — see [LICENSE](LICENSE).

[Flipper Zero]: https://flipperzero.one
