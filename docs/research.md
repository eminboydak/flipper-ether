# flipper-ether araştırma: TTRPG toolkit için Flipper Zero yetenekleri

> **Kapsam.** Bu belge 7 araştırma sorusunu kaynaklı olarak yanıtlar: NFC, LF RFID, IR,
> GPIO, cihaz-içi (standalone) uygulama yolları, ses benzeri modülasyon ve ekran/sahne
> gösterimi. Amaç: PC-kontrollü (CLI/MCP/web) ve masa başı (standalone) kullanım için
> hangi yolun gerçekçi olduğunu belirlemek.
>
> **Yöntem.** Donanım fişte değil → **hiçbir cihaz komutu çalıştırılmadı**. Bulgular üç
> birincil kaynaktan: (1) resmi firmware `dev` dalı kaynağı, (2) resmi protobuf şeması
> `flipperzero-protobuf` `dev`, (3) projede kullanılan `flipper-rpc 0.9.5` yerel kaynağı.
> Ek olarak iki topluluk MCP sunucusu ve wiki/doxygen belgeleri. `❓` = doğrulanmamış.
>
> **Semboller.** ✅ gerçekçi/kaynaklı · ⚠️ kısıtlı · ❌ gerçekçi değil · ❓ doğrulanmadı

---

## Kaynaklar (kısa dizin)

| Kaynak                         | URL                                                                                         |
| ------------------------------ | ------------------------------------------------------------------------------------------- |
| Protobuf şeması (`dev`)        | https://github.com/flipperdevices/flipperzero-protobuf                                      |
| `flipper.proto` (`Main` oneof) | https://raw.githubusercontent.com/flipperdevices/flipperzero-protobuf/dev/flipper.proto     |
| `application.proto`            | https://raw.githubusercontent.com/flipperdevices/flipperzero-protobuf/dev/application.proto |
| `gui.proto` · `gpio.proto`     | aynı depo `/dev/`                                                                           |
| Protobuf Changelog             | https://raw.githubusercontent.com/flipperdevices/flipperzero-protobuf/dev/Changelog         |
| Firmware `dev`                 | https://github.com/flipperdevices/flipperzero-firmware                                      |
| RPC çekirdek / GUI             | `applications/services/rpc/rpc.c`, `rpc_app.c`, `rpc_gui.c`                                 |
| CLI dış pluginleri             | `applications/main/{nfc,lfrfid,infrared}/…`, `applications/main/subghz/subghz_cli.c`        |
| flipper-rpc (yerel)            | `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/flipper-rpc-0.9.5/`                 |
| flipperzero-rs                 | https://github.com/flipperzero-rs/flipperzero-rs · şablon: `flipperzero-template`           |
| JS doxygen                     | https://developer.flipper.net/flipperzero/doxygen/js.html                                   |
| JS yetenek wiki                | https://github.com/jamisonderek/flipper-zero-tutorials/wiki/JavaScript                      |
| busse MCP                      | https://github.com/busse/flipperzero-mcp                                                    |
| yairhdz24 MCP                  | https://github.com/yairhdz24/flipper-mcp                                                    |
| fmtx (ses/FSK)                 | https://github.com/yo3gnd/fmtx                                                              |

Yerel dosya referansları: `crates/ether-core/src/device.rs`, `crates/ether-cli/src/main.rs`
(projedeki mevcut kod) ve `flipper-rpc-0.9.5/src/...`.

---

## 1. NFC — protobuf RPC üzerinden okuma

### Bulgu: protobuf'ta NFC **yok**

- Resmi `flipper.proto` `Main.content` oneof'u **NFC/RFID/IR/SubGHz mesajı içermiyor**.
  Oneof tag 4–75 arasıdır; `storage/system/app/gui/gpio/property/desktop` vardır, `nfc` yok.
  Kaynak: https://raw.githubusercontent.com/flipperdevices/flipperzero-protobuf/dev/flipper.proto
  (yerel kopya: `flipper-rpc-0.9.5/src/proto/flipper.rs:29-175` — `grep -i nfc` boş).
- Depo dosya envanteri: `flipper, storage, system, application, gui, gpio, property, desktop`.
  **`nfc.proto` yok.** Changelog 0.0→0.25 arasında NFC hiçbir zaman eklenmemiş
  (https://raw.githubusercontent.com/flipperdevices/flipperzero-protobuf/dev/Changelog).
- `flipper-rpc 0.9.5` `Request` enum'u da NFC içermez (`src/rpc/req.rs:39-160`).
  → **"NFC read request/response adı" diye bir protobuf API'si yoktur.** ❌

### Mevcut MCP sunucuları nasıl yapıyor?

- **busse/flipperzero-mcp**: modüller `systeminfo, badusb, music, connection` —
  **NFC modülü yok** (kod araması 0 eşleşme). README araç listesinde NFC/RFID/IR yok.
- **yairhdz24/flipper-mcp**: README giriş metni "RF / NFC / IR / GPIO" diyor, **ama
  `server.py`'de NFC/RFID tool'u yok** (35 tool: `flipper_ir_send`, `flipper_subghz_*`,
  `flipper_gpio` var; `nfc_*`/`rfid_*` yok). "nfc" eşleşmeleri yalnız docstring/doc
  (`flipper_app_start` örneği `'NFC'`, araştırma notları). → **İddia edilmiş ama
  implemente edilmemiş.** Bu iki sunucu da NFC'yi RPC ile yapmıyor.

### Gerçek yol: metin CLI `nfc` alt-kabuğu (nested shell)

- `nfc` bir **alt-kabuktur**: kendi MOTD'si, kendi prompt'u `[nfc]>: `, kendi komut
  kümesi; çıkmak için `exit`. **NFC masaüstü uygulaması açıkken çalışmaz**
  (`nfc_cli.c:110-116`: "NFC app is running, unable to run NFC CLI at the same time!").
  Kaynak: https://github.com/flipperdevices/flipperzero-firmware/blob/dev/applications/main/nfc/cli/nfc_cli.c
- Alt komutlar (`nfc_cli_commands.c`): `apdu, raw, emulate, mfu, scanner, dump, field`.
- **Okuma (UID + payload):**
  - `scanner [-t]` → yalnız etiket tipini/protokol ağacını algılar
    (`nfc_cli_command_scanner.c`); UID'yi doğrudan yazmaz.
  - `dump [-f <path>] [-p <proto>] [-k <key>] [-t <ms>]` → **kartı okur, UID + veriyi
    `.nfc` dosyasına yazar**, "Dump saved to '<path>'". Varsayılan timeout 5000 ms,
    varsayılan yol `/ext/nfc/dump-<ts>.nfc`. Protokol seçmezse önce algılar
    (`nfc_cli_command_dump.c`). → **Akış:** `nfc` kabuğuna gir → `dump -f /ext/ether/x.nfc`
    → `exit` → RPC `storage_read` ile host'a al → UID/veriyi parse et.
- **Emülasyon (PC'den "kapı açılır" sahnesi):** `emulate -f <path>` → `.nfc` dosyasını
  emüle eder, **Ctrl+C'ye (0x03) kadar bloklar**. Desteklenen protokoller:
  `Iso14443_3a, Iso14443_4a, Iso15693_3, MfUltralight, MfClassic, Slix, Felica`
  (`nfc_cli_command_emulate.c:29-37`). → **PC emülasyonu tetikleyebilir** ✅ (gerçekçi),
  ama sub-shell durum makinesi + dosya SD'de olmalı; PC 0x03 ile durdurur.

### Sonuç (NFC)

- RPC ile okuma/emülasyon: **❌ yok** (protobuf'ta hiç yok).
- Metin CLI ile: **✅ okuma (`dump`) + emülasyon (`emulate`)** — sub-shell state
  machine gerektirir. MCP öncülü yok (ikisi de yapmamış) → bizim için ilk uygulayan biz oluruz.
- Uygun prop etiketleri: ucuz NTAG213/MIFARE Ultralight (`.nfc` dosyası yazılabilir).

---

## 2. LF RFID (125 kHz)

### Bulgu: protobuf'ta RFID de **yok** (aynı neden — §1).

### Gerçek yol: metin CLI `rfid` (dış plugin `cli_rfid.fal`, ParallelSafe **değil**)

- `rfid read [normal|indala|ask|psk]` → Ctrl+C'ye kadar akar; okumada
  **`<Proto> <HEXDATA>`** + render edilmiş bilgi basar (`lfrfid_cli.c`; serial_cli.md §rfid).
- `rfid <write|emulate> <key_type> <key_data>` → yaz / emüle (Ctrl+C ile durur).
- `rfid raw_read <ask|psk> <file>` · `raw_emulate <file>` · `raw_analyze <file>`.
- **App açıkken çalışmaz** (ParallelSafe değil) → RPC oturumu düşürülmeli (mevcut mimari
  zaten bunu yapıyor).

### Desteklenen protokoller · pratiklik

- EM4100 (+clock varyantları), Electra, HID Prox (H10301 vb.), Indala 26, IoProx XSF,
  AWID, FDX-A/B, Pyramid, Viking, Jablotron, Paradox, PAC/Stanley, Keri, Nexwatch,
  Idteck, Gallagher… (resmi tech-specs + `lib/lfrfid/protocols/lfrfid_protocols.c` +
  `documentation/file_formats/LfRfidFileFormat.md`).
- **Hitag DESTEKLENMİYOR** ❌ — LFRFID tek yönlü iletişimdir; şifreli/challenge-response
  kartlar (Hitag2, Paxton Net2) okunamaz
  (https://awesome-flipper.com/faq/nfc-and-rfid · forum.flipper.net · Hitag1 PR #2658 açık).
- **Props için pratiklik ✅:** ucuz **T5577 / EM4100** kart & anahtar (birkaç kuruş) →
  `rfid write` ile EM4100 ID yazılır → tekrar tekrar kullanılır. Dayanıklı, manyetik
  olmayan, "RFID anahtarı" hilesi için ideal. EM4100 5 byte.
- **MCP öncülü:** busse yok; yairhdz24 README "RFID" diyor ama tool yok (§1 ile aynı).

---

## 3. IR — kazanan yol (doğrandı)

### Yol A — metin CLI (en basit, doğrulanmış) ✅

- **`ir tx <protocol> <address_hex> <command_hex>`** → tek mesaj gönderir.
- `ir tx RAW F:<freq> DC:<duty> <s0> <s1> ...` → ham (max 512 örnek).
- `ir universal <remote> <signal>` · `ir universal list <remote>` → evrensel kumanda.
- `ir rx [raw]` · `ir decode <in> [<out>]`.
- Kaynak: firmware `applications/main/infrared/infrared_cli.c` → serial_cli.md §ir;
  **çalışan örnek:** yairhdz24 `device.py`: `ir_send = run_cli(f"ir tx {protocol} {address} {command}")`.
- **`ir` dosya ALMAZ** → `.ir` dosyası host'ta parse edilir, buton başına `ir tx`
  çağrılır (ya da `ir universal`). `ir` dış plugin (`cli_ir.fal`), ParallelSafe değil.
- ⚠️ `ether-cli`'daki `Ir` komutu şu an stub (`crates/ether-cli/src/main.rs:447-450`).

### Yol B — RPC app akışı (resmi mobil uygulamanın yolu) ✅

`rpc_app.c:96-100` kanıtlar: **`args == "RPC"`** olduğunda firmware args'ı
`"RPC %08lX"` (RpcAppSystem imleci) ile değiştirir ve uygulamaya geçirir; uygulama bunu
parse edip RPC moduna girer. Akış:

1. `AppStart{name:"Infrared", args:"RPC"}` → uygulama RPC moduna girer.
2. `AppLoadFile{path:"/ext/infrared/TV.ir"}` → `InfraredCustomEventTypeRpcLoadFile` →
   remote dosyayı ayrı thread'te yükler (`infrared_scene_rpc.c:44-52`).
3. `AppButtonPressRelease{args:"Power" | index:N}` → `RpcButtonPressReleaseName/Index` →
   `infrared_tx_send_once_button_index` (**tek gönderim**, `infrared_scene_rpc.c:135-170`).
   - `args` boşsa `index` kullanılır (`rpc_app.c` button_press_release).
   - Basılı-tut için `AppButtonPress` → TX start, `AppButtonRelease` → TX stop.
4. `AppExit{}` → çıkar.

- protobuf alanları: `application.proto` `StartRequest{name,args}`, `AppLoadFileRequest{path}`,
  `AppButtonPressRequest{args,index}`, `AppButtonPressReleaseRequest{args,index}` (tag 75).
- `flipper-rpc` bu Request'leri içerir (`src/rpc/req.rs` `AppStart/AppLoadFile/
AppButtonPress/Release/PressRelease`). Projede `start_app_with_args`, `app_load_file`,
  `press_short`, `exit_app` zaten var (`crates/ether-core/src/device.rs:108-159`).

### Sonuç (IR)

- **Basit tek-buton TX → Yol A (`ir tx`)**: stateless, kanıtlanmış, en az durum.
- **Tam dosya / çok-buton / "remoteyi yükle-butona bas" → Yol B (RPC app)**: flipper-rpc
  ile hazır. Her ikisi de mevcut Session'a eklenebilir. ✅

---

## 4. GPIO — PC'den LED/role vs adreslenebilir (WS2812)

### RPC GPIO mevcut ✅

- `GpioSetPinMode{pin,mode}`, `GpioWritePin{pin,value}`, `GpioReadPin`, `GpioSetInputPull`,
  `GpioGet/SetOtgMode` — `gpio.proto`; flipper-rpc `src/proto/gpio.rs`, `src/rpc/req.rs`.
- Pinler: **PC0, PC1, PC3, PB2, PB3, PA4, PA6, PA7** (8 pin).
- Basit LED/rol: **✅** `mode=output` + `write high/low`. 3.3V tetikli rol kartı doğrudan;
  5V besleme için `GpioSetOtgMode(On)` (pin 1 / 5V). CLI karşılığı `gpio mode/set/read`
  (yerleşik, ParallelSafe değil; debug pinde y/n onayı sorar — serial_cli.md §gpio).

### WS2812 (adreslenebilir) — RPC ile **gerçekçi değil** ❌

- **Sebep:** WS2812 ~800 kHz bit zamanlaması (~1.25 µs/bit) + ≥50 µs reset gerektirir.
  Her RPC yazısı bir USB CDC round-trip'i (~ms) sürer → bit-bang imkansız. flipper-rpc
  GPIO API'sinde PWM/timer/yüksek hızlı toggle **yok** (yalnız mode/write/read —
  `gpio.proto` tamamı). CLI `gpio set` de aynı şekilde yavaş.
- **Öneri (props-tech.md ile aynı):** adreslenebilir LED için **ESP32 + WLED** (WiFi,
  hazır efektler, Mac'ten HTTP kontrol). Flipper yalnız **basit LED/rol** için kullanılır.
  Doğrulama: flipper-rpc GPIO proto'sunun yalnız 3 mesaj içermesi (yukarıda).

---

## 5. Standalone cihaz-içi uygulama — iki yol, karşılaştırma

### (a) Rust `.fap` — flipperzero-rs

- **SDK 88.2 = firmware 1.5.1**; `no_std` (yalnız `core`+`alloc`), `thumbv7em-none-eabihf`.
- Crate'ler: `flipperzero` (yüksek seviye: `furi, gpio, gui, storage, serial, notification,
dialogs, dolphin, io, datetime, toolbox, locale, version, path, prelude`),
  `flipperzero-sys` (unsafe), `flipperzero-rt`, `flipperzero-alloc`.
  Kaynak: https://github.com/flipperzero-rs/flipperzero-rs · `crates/flipperzero/src/`
- **Yüksek seviye modül YOK: `nfc`, `subghz`, `infrared`, `lfrfid`** (src dizininde yoklar)
  → bu alanlar için `flipperzero-sys` bindings (unsafe) ya da **C (ufbt)** gerekir.
  GUI (Canvas + `embedded-graphics`), storage, GPIO, notification Rust'ta var →
  "Parazit" tarzı GUI app mümkün.
- **Build/deploy** (flipperzero-template README):
  - `rustup toolchain install nightly` + `rustup target add thumbv7em-none-eabihf`
  - `cargo generate --git .../flipperzero-template` → `cargo build`
  - Deploy: **`flipperzero-tools`** (`cargo install --locked flipperzero-tools`) →
    `storage send <local>.fap /ext/apps/Examples/<name>.fap` ve `run-fap <local>.fap`;
    ya da SDK `storage.py` / `runfap.py`.
  - `cargo watch -s 'cargo build --release && run-fap ...'` ile hot-reload.
  - **`ufbt` C içindir**; Rust'ta derleme `cargo`'dur (ufbt değil).
- **Sınırlar:** `no_std`; `.fap` `api_version` uyum kontrolü → **Unleashed uyumu ❓**
  (88.2 = 1.5.1; Unleashed resmi sürümleri izler, yüklenebilir ama cihazda doğrulanmalı).

### (b) JS — SD üzerinde, derleme adımı yok

- **Resmi modüller** (developer.flipper.net doxygen/js.html): `badusb, event_loop, flipper,
gpio, gui, math, notification, serial, storage`.
- **Unleashed:** Momentum'un "neredeyse tüm" özellikleri — yalnız `usbdisk`/`storage-virtual`,
  `gui-textinput-illegalsymbols`, `widget-addicon` yok
  (https://github.com/jamisonderek/flipper-zero-tutorials/wiki/JavaScript-‐-Unleashed).
  → **`subghz` modülü VAR** ✅: `require("subghz"); subghz.transmitFile("/ext/....sub")`
  (RAW veya protokol dosyası; topluluk wiki'si + cagataycali cheat-sheet).
  `doesSdkSupport(["subghz"])` ile kontrol edilebilir.
- **Desteklenmeyen (tüm firmalar)** — jamisonderek wiki "Not supported":
  **NFC, RFID, IR**, iButton, U2F, subghz **RX/capture** (TX olur), ton/vibro,
  d-pad callback, gelişmiş UI ekranları, hassas timer. ❌
- **GUI JS:** `gui/submenu`, `gui/text_input`, `gui/dialog`, `widget`, dinamik `textbox` →
  "table mode" sahne metni/menü JS ile mümkün. `event_loop` önce `require` edilmeli.
- Örnek: `let eventLoop=require("event_loop"); let gui=require("gui"); ...`

### Öneri — özellik bazında yol ayrımı

| Özellik                  | PC-kontrollü (mevcut ether)                | Standalone                      |
| ------------------------ | ------------------------------------------ | ------------------------------- |
| Sub-GHz TX               | CLI `subghz tx_from_file` ✅ (kanıtlanmış) | **JS** `subghz.transmitFile` ✅ |
| IR                       | CLI `ir tx` / RPC app (§3) ✅              | C/Rust app (JS'te IR yok ❌)    |
| NFC okuma/emülasyon      | CLI `nfc` sub-shell (§1) ✅                | C/Rust app (JS'te NFC yok ❌)   |
| LF RFID                  | CLI `rfid` (§2) ✅                         | C/Rust app (JS'te RFID yok ❌)  |
| GPIO (basit LED/rol)     | RPC (§4) ✅                                | **JS** `gpio` ✅                |
| Sahne metni / menü       | Sanal ekran (§7) ✅                        | **JS** `gui` ✅                 |
| WS2812 / ses / subghz-RX | —                                          | **C (ufbt)** ya da ESP32+WLED   |

**Net kural:** **JS = subghz-TX + GUI + GPIO + storage** (derleme yok, Unleashed'de
çalışır → "table mode" script'i için ideal). **NFC / IR / RFID / WS2812 / ses / subghz-RX
= yerel uygulama** (C `ufbt` ana akım; Rust `.fap` GUI/storage/GPIO için, ama NFC/subghz/IR
high-level modül olmadığından bu alanlarda C tercih edilir).

---

## 6. Ses benzeri modülasyon (havadan prop sesi)

- **Stok yollar (OOK RAW): yalnız zarf/ritim — pitch yok.** `RAW_Data` µs zamanlamaları
  AM/OOK anahtarlama üretir; ses tonu taşımaz.
- **Gerçek ses mümkün mü?** Evet — **ama cihaz-içi özel kodla.** CC1101'in FSK sapma
  register'ı (0x15) ses hızında değiştirilebilir. **Kanıt:** `yo3gnd/fmtx` (C, GPL-3.0,
  "Flipper zero fm transmitter") → MP3/USB-audio → 48 kHz → birinci derece PDM ile
  CC1101'i **iki FSK durumu arasında çalkalar**; el-telsizi "FM'e benzer" duyar
  (https://github.com/yo3gnd/fmtx README: "wag the CC1101 between two FSK states").
  → "prop sesi havadan" **özel FAP ile mümkün**; **RPC/CLI/JS ile değil** (JS'te subghz
  yalnız TX, ses modülasyonu yok; CLI RAW OOK).
- **Alternatif (en basit gerçek ses):** Mac → telsiz **ses kablosu (VOX)**. Stok yollarla
  gerçek ses isteniyorsa bu tek pratik yol.
- Unleashed/Momentum ekstraları (freq analyzer, ek protokoller, JS subghz) ses modülasyonu
  **eklemez** — ses yalnız custom firmware/app (fmtx benzeri) ile.
- **Düzenleyici kısa not:** ISM bandı (315/433.92/868/902–928 MHz) duty-cycle limitlerine
  tabidir (ETSI/FCC); firmware bunu `flipper.proto` içindeki `Region.Band.duty_cycle`
  alanı ile **modeler** (Region bir RPC komutu değil, plain message). **Jamming/parazit
  asla** — mevcut politika zaten yasaklıyor (README §Safety). Ses denemeleri bile düşük
  güç + duty-cycle ile; lisanslı bant yok.

---

## 7. Ekran / sahe gösterimi — screen stream + sanal ekran

### `gui_start_screen_stream` — PC kareleri alır (canlı panel) ✅

- `StartScreenStreamRequest{}` → cihaz **`ScreenFrame{bytes data; ScreenOrientation}`**
  mesajlarını **`command_id=0` ile asenkron** gönderir (her display güncellemesinde),
  `StopScreenStreamRequest` ile biter. flipper-rpc: `Request::GuiStartScreenStream/Stop`
  (`src/rpc/req.rs:113-114`) + **`Response::GuiScreenFrame`** (`src/rpc/res.rs:85`) var.
- **Kare formatı (dışa/gelen):** 128×64, **1024 byte**, _column-major page-packed
  (SSD1306 GDDRAM)_: `pixel(x,y) = (data[(y>>3)*128+x] >> (y&7)) & 1`
  (yairhdz24 `rpc/session.py decode_framebuffer` — gerçek cihazda doğrulanmış;
  yairhdz24 `docs/research/rpc_protobuf.md` §5 aynı formülü verir).
  `orientation`: 0=H, 1=H_flip(180), 2=V(90), 3=V_flip(270).

### `start_virtual_display` — PC cihaz ekranına çizer (sıfır uygulama!) ✅

- `StartVirtualDisplayRequest{ScreenFrame first_frame?; bool send_input?}` → cihaz
  fullscreen viewport ile host buffer'ını çizer (`rpc_gui.c` start_virtual_display).
  **Sonraki kareler:** host `GuiScreenFrame` (tag 22) gönderir →
  `rpc_system_gui_virtual_display_frame_process` buffer'a `memcpy` + viewport update.
  Buffer **1024 byte** (`canvas_get_buffer_size`; FL-3511 notu: framebuffer/XBM ikisi de
  1024). `send_input=true` → fiziksel tuşlar host'a `GuiSendInputEvent` olarak geri akar.
  `StopVirtualDisplay` ile biter. flipper-rpc: `Request::GuiStart/StopVirtualDisplay`
  (`src/rpc/req.rs:115-117`) **var**.
- ⚠️ **flipper-rpc eksik:** sonraki kareleri göndermek için `Request::GuiScreenFrame`
  varyantı **YOK** (Content oneof'ta tag 22 var, `Request` enum'da yok — `req.rs:39-160`).
  → küçük ekleme gerekir (`Request::GuiScreenFrame(ScreenFrame)`) ya da `proto::Main`
  elle kurulur. Bu, "gizemli mesaj" için tek teknik boşluk.
- ⚠️ **Kritik format farkı:** _gelen_ screen-stream kareleri SSD1306 page-packed;
  _giden_ virtual-display kareleri **XBM** (row-major, horizontal, LSB=solda) — çünkü
  firmware `canvas_draw_xbm` ile çizer. **İki yön için ayrı codec** (yairhdz24
  rpc_protobuf.md §5: "Do not reuse one codec for both directions").
- **Sonuç:** "gizemli mesaj" **sıfır uygulama geliştirmeyle mümkün** ✅ — PC metni
  1024B XBM bitmap'e render eder, `StartVirtualDisplay` + `GuiScreenFrame` ile cihaz
  ekranına yazar. Canlı panel de `ScreenStream` ile. Not: RPC oturumu açıkken metin CLI
  kilitli (`start_rpc_session` USB kilidi) → sanal ekran ile subghz TX aynı anda değil
  (mevcut mimari oturumu düşürüp CLI'ya geçiyor — tutarlı).

---

## Öneri — fazlı uygulama + TDD etkileri

### Faz 0 — temel (şu anki durumun ötesi, hemen başlanabilir)

Taşıyıcı/CLI soyutlaması + **mock transport**. Bu, aşağıdaki her fazın testini mümkün kılar.

### Faz 1 — PC-kontrollü MVP (mevcut ether'e ekle)

- **IR:** `ether-cli Ir` stub'unu doldur → Yol A `ir tx`; ayrıca Yol B RPC app akışı.
- **Sanal ekran:** XBM encode + `Start/StopVirtualDisplay` + frame push.
- **GPIO:** RPC `SetPinMode`/`WritePin` (basit LED/rol).
- **NFC/RFID:** CLI sub-shell yöneticisi (`nfc`/`rfid` durum makinesi, prompt algılama,
  0x03 durdurma) → `dump`/`read` yanıtlarını parse, `emulate`/`write` tetikleme.

### Faz 2 — props etkileri

Hazır `.nfc`/`.sub`/`.ir` bankası → `/ext/ether/` altına yaz (mevcut içerik korunur) →
emüle/tx. Emülasyon "kapı açılır" sahnesi için.

### Faz 3 — standalone

- **JS "table mode" script** (subghz TX + GUI sahne metni + GPIO + storage) — PC'siz,
  derleme yok, Unleashed'de çalışır.
- **Yerel uygulama** yalnız NFC/IR/WS2812/ses için: **C (ufbt)** ana akım; Rust `.fap`
  GUI/storage/GPIO için (flipperzero-rs), ama NFC/subghz/IR high-level modül olmadığından
  bu alanlarda C tercih edilir.

### Faz 4 — ses

fmtx benzeri custom FAP (FSK PDM) ya da VOX ses kablosu (en basit gerçek ses).

### TDD — ne saf, ne donanım?

**Saf mantık (mock transport ile test edilebilir — hemen yazılabilir):**

- RF politikası (ISM allowlist, confirm gate, log) — _zaten var, genişletilebilir_.
- Sinyal üretimi (`.sub` RAW) — _zaten var_.
- **Parse/render:** `.sub` (Frequency/RAW_Data), `.ir` (buton → proto/addr/cmd),
  `.nfc` (UID/veri), **framebuffer encode/decode** (SSD1306 ↔ XBM, round-trip testi).
- **CLI komut üretimi + yanıt parse:** `ir tx …`, `rfid read <Proto> <HEX>`,
  `nfc dump` çıktısı, sub-shell prompt/`exit` durum makinesi.
- **RPC mesaj dizisi (sequence):** IR app akışı (`AppStart("RPC")→LoadFile→
PressRelease→Exit`), virtual-display (`Start→Frame…→Stop`) — mock transport ile
  sıralama doğrulaması.
- Politika: her TX `--confirm` + reason + log (mevcut `authorize`).

**Donanım gerektirir (cihaz fişteyken entegrasyon testi):**
Gerçek TX/RX, `nfc dump`/`emulate`, `rfid read`, sanal ekran render'ı, GPIO, JS script,
`.fap` yükleme/çalıştırma, ses (fmtx).

**Öncelik:** Faz 0+1'deki parse/render/sequence katmanlarının tamamı saf ve mock'lanabilir
→ önce onlar; cihaz bağlanınca yalnız "son mil" entegrasyonu test edilir. Bu, mevcut
`ether-core` (policy + signal + device Session) yapısıyla uyumlu ve `AGENTS.md` R-07
(değişiklik test olmadan bitmez) ile tutarlı.
