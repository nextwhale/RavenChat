# RavenChat

Chat and send files between **your own devices on your own network** — built around three ideas:

- **Intranet-only** — everything happens inside your LAN. Devices find each other and talk directly: no relay, no cloud, no third-party server in the middle.
- **No sign-up, ever** — no registration, no email, no phone number, no invite code, no subscription. Download it, run it, start chatting.
- **Your data is yours** — messages, contacts and received files stay on your own disk (the chat database is encrypted there). Nothing is uploaded anywhere, and there is no telemetry.

**Runs on** Windows · macOS (Apple Silicon and Intel) · Linux and HarmonyOS, and chats with phones and tablets through a browser page (scan the QR code, nothing to install). Every client speaks the same protocol, so Windows ↔ macOS ↔ Linux ↔ HarmonyOS ↔ phone browser all interoperate on one LAN.

**English** · [中文](README_zh.md)

![Chat list](docs/images/chat.png) ![Nearby devices](docs/images/contacts.png)

---

## Features

- **Zero-config discovery** — UDP broadcast, multicast and subnet sweep run in parallel; devices on the same LAN show up automatically, no IP typing.
- **Direct LAN transfer** — messages and files travel straight between two devices, never through a third-party server.
- **Scan to use** — one click in the tray shows a QR code; scanning it opens a web client on your phone (no app install).
- **Text, images, files** — plus quoted replies, clickable links and self-destructing messages (30 minutes to 24 hours).
- **Real encryption** — X25519 key agreement with AES-256-GCM for message payloads; the local chat database is encrypted on disk too.
- **Desktop pet** — click the pet and your contacts fan out around it; drag a file onto an avatar to send it straight to that device. Four skins included.
- **19 UI languages** — follow the system locale, change it in settings, or force it with `--lang=`.

## Screenshots

Chat list on the left, contacts (nearby devices) on the right — a green dot means the device is online, with its LAN address shown under the name.

![Chat conversation view](docs/images/chat-view.png)

Open a conversation to reply, quote, delete (local only) or recall a message (within 3 minutes, synced to the peer). The green tick on your own bubbles means the other side received it.

![QR code page](docs/images/qr.png)

The QR code encodes `http://<your LAN IP>:39281/m`; point your phone camera at it to open the mobile page.

![RavenChat running in a phone browser](docs/images/phone.png)

The same conversation on a phone — no app to install, the browser page speaks the same protocol and encryption as the desktop builds.

## Desktop pet & quick actions

Click the pet once and the reachable contacts fan out in a ring around it. Drag files from Explorer / Finder onto one avatar — the avatar lights up green while you hover — and release to send. If you drop a file anywhere on the pet instead, the ring opens by itself so you can pick the target.

![A file being dragged onto a contact avatar](docs/images/drop.png)

| Action | What it does |
| --- | --- |
| Single click the pet | Expands / collapses the contact ring (with no contacts yet, it opens the panel on the contacts page) |
| Drag a file over the pet | The ring pops up on its own while you keep holding the file |
| Drop a file on an avatar | Sends it to that device immediately — images ≤ 3 MB travel as image messages, anything else as a file offer |
| Click an avatar | Opens that conversation in the panel |
| Double click the pet | Opens the main panel |
| Right click the pet | Skin picker (Windows) |
| Drag the pet | Moves it anywhere on screen; the position is remembered |
| Click outside the ring | Collapses it |
| Tray menu | QR code page · pause receiving · show/hide the pet · quit |
| Pin button in the panel | Keeps the panel open when it loses focus |
| Unread | Red badge on the pet, a sender + snippet bubble above its head, blinking tray icon — click the bubble to jump to the message |

## How devices find each other (and the QR code)

Discovery is entirely local, with no central node:

1. Every device announces itself over UDP every **2 seconds** to the broadcast address and the multicast group **239.77.78.69** on port **53316**. The `Announce` payload carries a random 64-bit device ID, name, platform, listening port, accepting flag, X25519 public key and avatar.
2. Any `Announce` is registered as a contact; **7 seconds** without a heartbeat marks it offline. On exit the app sends `Bye` so it disappears immediately.
3. When broadcast is filtered by the router, a unicast sweep of the local subnet runs every **60 seconds** (custom subnets can be configured) to pick up stragglers.
4. The contact list keeps at most **64** devices so large subnets don't flood the UI.
5. Phones without the app just scan the QR code: `http://<IP>:39281/m` opens a browser client that performs the same X25519 + AES-GCM exchange via WebCrypto and talks to the desktop app.

## Connection & transport architecture

```mermaid
flowchart LR
    subgraph A["Device A · RavenChat"]
        A1["Discovery<br/>Announce / Bye"]
        A2["Transfer service<br/>HTTP/1.1 :39281"]
        A3["X25519 + AES-256-GCM"]
    end

    subgraph LAN["Local network (no server)"]
        L1["UDP :53316<br/>broadcast / multicast 239.77.78.69"]
        L2["TCP :39281<br/>HTTP frames · encrypted payload"]
        L3["Subnet unicast sweep · every 60s"]
    end

    subgraph B["Device B / phone"]
        B1["Discovery"]
        B2["Transfer service / browser client"]
    end

    A1 <--> L1
    A1 --> L3
    L1 <--> B1
    A2 <--> L2
    L2 <--> B2
    L3 --> B1
```

- **Discovery traffic**: UDP, JSON, plaintext (only public metadata such as name, platform and public key).
- **Signalling and content**: one HTTP/1.1 surface — `/api/text` for messages, `/api/offer` + `/api/file` for two-phase file transfer (offer first, upload after the peer accepts), plus `/api/ping`, `/api/peers` and `/m` for the mobile page.
- **Files**: up to 64 MB each; offers wait 120 seconds for a decision and expire after 10 minutes; 64 KB header cap; 10 s read/write timeouts.
- **Ports**: 53316/UDP for discovery, 39281/TCP for transfers and the QR landing page (listening on `0.0.0.0`).

## Security & encryption

```mermaid
flowchart LR
    M["plaintext message"] --> K["key<br/>SHA-256(X25519 shared secret)"]
    M --> E
    K --> E["AES-256-GCM<br/>random 12-byte nonce"]
    E --> W["LSE1: + base64(nonce ‖ ciphertext)"]
    W --> H["HTTP body"]
```

- Each device generates a static **X25519** key pair at startup and broadcasts its public key in `Announce`. Both sides derive a shared secret with static ECDH; **SHA-256** expands it into a 32-byte symmetric key.
- Payloads are sealed with **AES-256-GCM** (authenticated) and wrapped as `LSE1:` + base64(nonce ‖ ciphertext).
- The local `chats.db` is encrypted with the same AES-256-GCM scheme, keyed by `store.key` inside the data directory.
- The mobile web client performs the same handshake and encryption with WebCrypto, so it interoperates with the desktop app.

**Current security boundaries (please read)**:

- There is no identity verification, fingerprint check or pairing/trust step: any device on the same subnet can talk to you. Use it on networks you trust (home, office intranet).
- File contents are currently sent unencrypted and without hash verification — encrypt sensitive files yourself before sending.
- A plaintext fallback exists for compatibility: payloads without the `LSE1:` prefix are processed as plaintext.
- The transport is HTTP, not HTTPS; encryption covers the message payload only.

## Languages

**19** UI languages, following the system locale by default; switch in settings or pass `--lang=en`:

简体中文 · 繁體中文 · English · 日本語 · 한국어 · Español · Português · Français · Deutsch · Italiano · Русский · Türkçe · Tiếng Việt · Bahasa Indonesia · Bahasa Melayu · العربية · हिन्दी · ไทย · Polski

Language tags for `--lang=`: `zh-Hans` `zh-Hant` `en` `ja` `ko` `es` `pt` `fr` `de` `it` `ru` `tr` `vi` `id` `ms` `ar` `hi` `th` `pl`.

## Platforms & downloads

| Platform | Artifact |
| --- | --- |
| Windows x64 | `RavenChat-0.0.1-windows-x64.zip` (contains `RavenChat.exe`) |
| macOS (Apple Silicon) | `RavenChat-0.0.1-macos-arm64.zip` (contains `RavenChat.app`) |
| macOS (Intel) | `RavenChat-0.0.1-macos-x64.zip` (contains `RavenChat.app`) |
| Linux x64 (GTK4 required) | `RavenChat-0.0.1-linux-x64.tar.gz` (contains `RavenChat`) |
| HarmonyOS arm64 | `RavenChat-0.0.1-harmonyos-arm64-unsigned.hap` (unsigned — re-sign before installing) |

Download and extract the archive for your platform from [Releases](https://github.com/nextwhale/RavenChat/releases) — no installer needed for the desktop builds: drag `RavenChat.app` to Applications on macOS, double-click `RavenChat.exe` on Windows, or run the extracted `RavenChat` on Linux.

The HarmonyOS package is shipped **unsigned**: it cannot be installed as-is. Open it in DevEco Studio and sign it with your own certificate/profile, or sign it with the `hvigor`/`hapsigner` toolchain before `hdc install`.

## Build from source

```bash
# Rust 1.85+ required (raven-app uses edition 2024)
cargo build --release -p raven-app
# output: target/release/RavenChat(.exe)
```

Linux also needs GTK4 development headers:

```bash
sudo apt-get install -y libgtk-4-dev
```

For HarmonyOS, use the nshm packaging toolchain inside `crates/raven-app` (output lands in `.nsh/out/harmonyos/`).

## Data directories

| Content | Location |
| --- | --- |
| Data dir (Windows) | `%APPDATA%\RavenChat` |
| Data dir (macOS / Linux) | `~/.RavenChat` |
| Received files | `~/Downloads/RavenChat/received` |

Override the data directory with the `RAVEN_DATA_DIR` environment variable.

## Known limitations

- The desktop pet is a no-op on Linux; tray and panel still work.
- The panel hides on focus loss by default (it can be pinned).
- Files are buffered in memory; 64 MB per file.

## License

**GNU General Public License v3.0 only** (`GPL-3.0-only`) — full text in [LICENSE](LICENSE).

You may use, modify and redistribute this software, including commercially, but any fork or derivative you distribute must also be licensed under GPL-3.0 and ship its complete corresponding source. No warranty.

**Trademarks and branding are not licensed.** GPL-3.0 covers the code only, not the "RavenChat" name, the raven logo, the app/tray icons or the desktop-pet artwork. If you publish a modified build, rename it and replace that branding — see [TRADEMARK.md](TRADEMARK.md).

Releases published before this license change were distributed under MIT and remain available under MIT for those copies.
