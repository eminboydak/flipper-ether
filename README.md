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

| Crate        | Role                                                                                                     |
| ------------ | -------------------------------------------------------------------------------------------------------- |
| `ether-core` | Connection helpers (`flipper-rpc`) + **RF safety policy**: ISM allowlist, confirm gate, transmission log |
| `ether-cli`  | `ether status \| tx \| spectrum \| ir`                                                                   |
| `ether-mcp`  | MCP server (`rmcp`): `flipper_status`, `flipper_tx_raw`, `flipper_spectrum`, `flipper_ir_send`           |

Stack: `rmcp` (official Rust MCP SDK) · `flipper-rpc` (official protobuf RPC
bindings) · `serialport`/tokio.

## Status

**Working (v0.1, 2026-12-04):** policy core + tests; real-device chain
verified end-to-end — port discovery, RPC ping, read-only `ls`/`cat`, **and
generated-signal TX** (`tx-gen`: host-generated RAW → `/ext/ether/gen.sub` →
SubGhz open → Send → transmit → back). Spectrum + IR chains pending.

Known note: after a RAW send the Flipper screen went away (app self-exit or
screen sleep — to be pinned down). Spectrum/IR next.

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
