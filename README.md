# RavenChat

Chat and send files between **your own devices on your own network** — built around three ideas:

- **Intranet-only** — everything happens inside your LAN. Devices find each other and talk directly: no relay, no cloud, no third-party server in the middle.
- **No sign-up, ever** — no registration, no email, no phone number, no invite code, no subscription. Download it, run it, start chatting.
- **Your data is yours** — messages, contacts and received files stay on your own disk (the chat database is encrypted there). Nothing is uploaded anywhere, and there is no telemetry.

**Runs on** Windows · macOS (Apple Silicon) · Linux and HarmonyOS, and chats with phones and tablets through a browser page (scan the QR code, nothing to install). Every client speaks the same protocol, so Windows ↔ macOS ↔ Linux ↔ HarmonyOS ↔ phone browser all interoperate on one LAN.

[English](#english) · [中文](#中文)

![Chat list](docs/images/chat.png) ![Nearby devices](docs/images/contacts.png)

---

## English

### Features

- **Zero-config discovery** — UDP broadcast, multicast and subnet sweep run in parallel; devices on the same LAN show up automatically, no IP typing.
- **Direct LAN transfer** — messages and files travel straight between two devices, never through a third-party server.
- **Scan to use** — one click in the tray shows a QR code; scanning it opens a web client on your phone (no app install).
- **Text, images, files** — plus quoted replies, clickable links and self-destructing messages (30 minutes to 24 hours).
- **Real encryption** — X25519 key agreement with AES-256-GCM for message payloads; the local chat database is encrypted on disk too.
- **Desktop pet** — click the pet and your contacts fan out around it; drag a file onto an avatar to send it straight to that device. Four skins included.
- **19 UI languages** — follow the system locale, change it in settings, or force it with `--lang=`.

### Screenshots

Chat list on the left, contacts (nearby devices) on the right — a green dot means the device is online, with its LAN address shown under the name.

![Chat conversation view](docs/images/chat-view.png)

Open a conversation to reply, quote, delete (local only) or recall a message (within 3 minutes, synced to the peer). The green tick on your own bubbles means the other side received it.

![QR code page](docs/images/qr.png)

The QR code encodes `http://<your LAN IP>:39281/m`; point your phone camera at it to open the mobile page.

![RavenChat running in a phone browser](docs/images/phone.png)

The same conversation on a phone — no app to install, the browser page speaks the same protocol and encryption as the desktop builds.

### Desktop pet & quick actions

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

### How devices find each other (and the QR code)

Discovery is entirely local, with no central node:

1. Every device announces itself over UDP every **2 seconds** to the broadcast address and the multicast group **239.77.78.69** on port **53316**. The `Announce` payload carries a random 64-bit device ID, name, platform, listening port, accepting flag, X25519 public key and avatar.
2. Any `Announce` is registered as a contact; **7 seconds** without a heartbeat marks it offline. On exit the app sends `Bye` so it disappears immediately.
3. When broadcast is filtered by the router, a unicast sweep of the local subnet runs every **60 seconds** (custom subnets can be configured) to pick up stragglers.
4. The contact list keeps at most **64** devices so large subnets don't flood the UI.
5. Phones without the app just scan the QR code: `http://<IP>:39281/m` opens a browser client that performs the same X25519 + AES-GCM exchange via WebCrypto and talks to the desktop app.

### Connection & transport architecture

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

### Security & encryption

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

### Languages

**19** UI languages, following the system locale by default; switch in settings or pass `--lang=en`:

简体中文 · 繁體中文 · English · 日本語 · 한국어 · Español · Português · Français · Deutsch · Italiano · Русский · Türkçe · Tiếng Việt · Bahasa Indonesia · Bahasa Melayu · العربية · हिन्दी · ไทย · Polski

Language tags for `--lang=`: `zh-Hans` `zh-Hant` `en` `ja` `ko` `es` `pt` `fr` `de` `it` `ru` `tr` `vi` `id` `ms` `ar` `hi` `th` `pl`.

### Platforms & downloads

| Platform | Artifact |
| --- | --- |
| Windows x64 | `RavenChat-0.0.1-windows-x64.exe` |
| macOS (Apple Silicon) | `RavenChat-0.0.1-macos-arm64` |
| Linux x64 (GTK4 required) | `RavenChat-0.0.1-linux-x64` |
| HarmonyOS arm64 | `RavenChat-0.0.1-harmonyos-arm64-unsigned.hap` (unsigned — re-sign before installing) |

Grab the file for your platform from [Releases](https://github.com/nextwhale/RavenChat/releases) — no installer needed for the desktop builds.

The HarmonyOS package is shipped **unsigned**: it cannot be installed as-is. Open it in DevEco Studio and sign it with your own certificate/profile, or sign it with the `hvigor`/`hapsigner` toolchain before `hdc install`.

### Build from source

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

### Data directories

| Content | Location |
| --- | --- |
| Data dir (Windows) | `%APPDATA%\RavenChat` |
| Data dir (macOS / Linux) | `~/.RavenChat` |
| Received files | `~/Downloads/RavenChat/received` |

Override the data directory with the `RAVEN_DATA_DIR` environment variable.

### Known limitations

- The desktop pet is a no-op on Linux; tray and panel still work.
- The panel hides on focus loss by default (it can be pinned).
- Files are buffered in memory; 64 MB per file.

### License

**GNU General Public License v3.0 only** (`GPL-3.0-only`) — full text in [LICENSE](LICENSE).

You may use, modify and redistribute this software, including commercially, but any fork or derivative you distribute must also be licensed under GPL-3.0 and ship its complete corresponding source. No warranty.

**Trademarks and branding are not licensed.** GPL-3.0 covers the code only, not the "RavenChat" name, the raven logo, the app/tray icons or the desktop-pet artwork. If you publish a modified build, rename it and replace that branding — see [TRADEMARK.md](TRADEMARK.md).

Releases published before this license change were distributed under MIT and remain available under MIT for those copies.

---

## 中文

只在你自己的内网里，和自己的设备聊天、互传文件 —— 三条原则：

- **内网通讯**：一切都在你自己的局域网里完成。设备自动互相发现、点对点直连，没有中继、不上云、不经过任何第三方服务器。
- **永远无需注册**：不要账号、不要邮箱、不要手机号、不要邀请码、不订阅。下载、运行、直接开聊。
- **数据是你的**：消息、联系人、收到的文件都只落在你自己的磁盘上（会话库还是加密落盘的）。不上传、不埋点、不存副本。

**支持的系统与设备端**：Windows · macOS（Apple Silicon）· Linux · HarmonyOS 客户端，以及手机 / 平板上的浏览器网页版（扫码打开，免安装 App）。这几类设备端跑的是同一套协议，同一局域网内 Windows ↔ macOS ↔ Linux ↔ 鸿蒙 ↔ 手机浏览器都能互相聊天、互发文件。

### 特性

- **零配置发现**：UDP 广播 + 组播 + 网段扫描三路并行，同网段设备自动上线，无需输入 IP。
- **局域网直连**：消息与文件在两台设备之间直传，不经过任何第三方服务器。
- **扫码即用**：托盘菜单一键出二维码，手机扫码打开网页版（免安装 App）即可互传。
- **消息与文件**：文字、图片、文件、引用回复、可点击链接，以及 30 分钟 ~ 24 小时的阅后即焚。
- **密码学加密**：X25519 密钥协商 + AES-256-GCM 加密消息正文，本地会话库同样加密落盘。
- **桌宠陪伴**：桌面上一只小宠物，单击展开联系人环形，把文件拖到某个联系人的头像上就发给他；内置 4 种皮肤。
- **19 种界面语言**：跟随系统自动选择，也可在设置里手改或用 `--lang=` 指定。

### 界面

左图是会话列表，右图是联系人（附近设备）——带绿点的设备当前在线，头像下方显示其局域网地址。

![聊天会话视图](docs/images/chat-view.png)

点开会话即可回复、引用、删除（仅本机）或撤回消息（3 分钟内，并同步到对端）；自己发出的气泡带绿勾表示对端已收到。

![二维码页](docs/images/qr.png)

二维码内容为 `http://<本机局域网 IP>:39281/m`，手机相机扫一下就能打开手机版页面。

![手机浏览器里的 RavenChat](docs/images/phone.png)

同一个会话在手机上的样子——免安装 App，网页版与桌面端走同一套协议与加密。

### 桌宠与便捷操作

单击桌宠，能联系到的设备就绕着它排成一圈。把资源管理器 / 访达里的文件拖到某个头像上——悬停时该头像会亮起绿色描边——松手即发送。直接把文件丢在宠物本体上，环形会自动展开，再由你挑一个接收对象。

![拖文件到联系人头像上（悬停高亮）](docs/images/drop.png)

| 操作 | 效果 |
| --- | --- |
| 单击宠物 | 展开 / 收起联系人环形（一个联系人都没有时，改为打开面板的联系人页） |
| 按住文件拖到宠物上 | 环形自动弹出，跟着光标等你选头像 |
| 在头像上松手 | 立即发给该设备：图片 ≤ 3 MB 按图片消息发，其余按文件 offer 发（对方仍需确认接收） |
| 单击某个头像 | 打开与该设备的会话并展开面板 |
| 双击宠物 | 打开主面板 |
| 右键宠物 | 切换皮肤（Windows） |
| 拖动宠物 | 挪到屏幕任意位置，位置会记住 |
| 点环形以外的区域 | 收起环形 |
| 托盘菜单 | 二维码页 · 暂停接收 · 显示/隐藏桌宠 · 退出 |
| 面板上的图钉 | 钉住面板，失焦也不收起 |
| 未读提醒 | 宠物右上角红点 + 头顶气泡（发送人 + 摘要），托盘图标明暗闪烁；点气泡直接跳到那条消息 |

### 客户端互相发现（含二维码）

发现完全发生在局域网内，没有任何中心节点：

1. 每台设备每 **2 秒** 通过 UDP 向广播地址与组播组 **239.77.78.69**（端口 **53316**）发一条 `Announce` 报文，内容包含：随机 64 位设备 ID、昵称、平台、接收端口、是否接受接收、X25519 公钥、头像。
2. 收到 `Announce` 就登记为联系人；**7 秒**没有新心跳视为离线。退出时主动发 `Bye`，立即从列表消失。
3. 广播被路由器隔离时，额外每 **60 秒** 对所在网段做一轮单播扫描（也支持手动指定要扫描的网段），把漏掉的设备捞回来。
4. 联系人列表最多保留 **64** 台设备，避免大网段下界面被刷爆。
5. 手机不想装 App 时，扫二维码打开 `http://<IP>:39281/m`，浏览器里用 WebCrypto 做同样的 X25519 + AES-GCM 加密，与桌面端互通。

### 连接与传输架构

```mermaid
flowchart LR
    subgraph A["设备 A · RavenChat"]
        A1["发现模块<br/>Announce / Bye"]
        A2["传输服务<br/>HTTP/1.1 :39281"]
        A3["X25519 + AES-256-GCM"]
    end

    subgraph LAN["局域网（无服务器）"]
        L1["UDP :53316<br/>广播 / 组播 239.77.78.69"]
        L2["TCP :39281<br/>明文 HTTP 帧 · 加密载荷"]
        L3["网段单播扫描 · 每 60 秒"]
    end

    subgraph B["设备 B / 手机"]
        B1["发现模块"]
        B2["传输服务 / 浏览器 H5"]
    end

    A1 <--> L1
    A1 --> L3
    L1 <--> B1
    A2 <--> L2
    L2 <--> B2
    L3 --> B1
```

- **发现报文**：UDP，JSON，明文（只含昵称、平台、公钥等公开信息）。
- **信令与内容**：同一套 HTTP/1.1 接口承载——`/api/text`（文字）、`/api/offer` + `/api/file`（文件两阶段：先发 offer，对方确认后再上传整份文件）、`/api/ping`、`/api/peers`、`/m`（手机页面）等。
- **文件**：单份上限 64 MB，待确认的 offer 120 秒内有效、10 分钟后过期；请求头上限 64 KB，读写超时各 10 秒。
- **端口**：发现用 53316（UDP），传输与二维码页面用 39281（TCP，监听 `0.0.0.0`）。

### 安全与加密

```mermaid
flowchart LR
    M["消息明文"] --> K["密钥<br/>SHA-256(X25519 共享密钥)"]
    M --> E
    K --> E["AES-256-GCM<br/>随机 12 字节 nonce"]
    E --> W["LSE1: + base64(nonce ‖ 密文)"]
    W --> H["HTTP 正文"]
```

- 每台设备启动时生成一对 **X25519** 静态密钥，公钥随 `Announce` 一起广播；双方用静态 ECDH 得到共享密钥，**SHA-256** 派生出 32 字节对称密钥。
- 正文用 **AES-256-GCM** 加密（含认证标签），密文封装为 `LSE1:` + base64(nonce ‖ 密文)。
- 本地 `chats.db` 也用同一套 AES-256-GCM 加密落盘，密钥为数据目录里的 `store.key`。
- 手机网页版用浏览器 WebCrypto 实现同样的协商与加密，与桌面端互通。

**当前的安全边界（请如实知悉）**：

- 没有身份校验、指纹比对或配对信任流程：同一网段里任何设备都可以与你通信，请只在可信网络（家里、办公室内网）使用。
- 文件正文当前不加密、也不做哈希校验；敏感文件请自行加密后再发。
- 为兼容旧版本保留了明文降级：不带 `LSE1:` 前缀的载荷按明文处理。
- 传输层是 HTTP 而非 HTTPS，加密只覆盖消息载荷本身。

### 多语言

内置 **19 种**界面语言，默认跟随系统，也可在设置里切换或用命令行参数指定（`--lang=zh-Hans`）：

简体中文 · 繁體中文 · English · 日本語 · 한국어 · Español · Português · Français · Deutsch · Italiano · Русский · Türkçe · Tiếng Việt · Bahasa Indonesia · Bahasa Melayu · العربية · हिन्दी · ไทย · Polski

语言标签：`zh-Hans` `zh-Hant` `en` `ja` `ko` `es` `pt` `fr` `de` `it` `ru` `tr` `vi` `id` `ms` `ar` `hi` `th` `pl`。

### 平台与下载

| 平台 | 产物 |
| --- | --- |
| Windows x64 | `RavenChat-0.0.1-windows-x64.exe` |
| macOS (Apple Silicon) | `RavenChat-0.0.1-macos-arm64` |
| Linux x64（需 GTK4） | `RavenChat-0.0.1-linux-x64` |
| 鸿蒙 HarmonyOS arm64 | `RavenChat-0.0.1-harmonyos-arm64-unsigned.hap`（未签名，安装前需自行签名） |

到 [Releases](https://github.com/nextwhale/RavenChat/releases) 下载对应文件即可，桌面端免安装。

鸿蒙安装包是 **未签名** 的 HAP，不能直接安装：请在 DevEco Studio 里用自己的证书/Profile 重新签名，或用 `hvigor`/`hapsigner` 签名后再 `hdc install`。

### 从源码构建

```bash
# 需要 Rust 1.85+（raven-app 使用 edition 2024）
cargo build --release -p raven-app
# 产物：target/release/RavenChat(.exe)
```

Linux 额外需要 GTK4 开发库：

```bash
sudo apt-get install -y libgtk-4-dev
```

鸿蒙 HAP 需使用 nshm 打包链，在 `crates/raven-app` 下执行打包命令（产物在 `.nsh/out/harmonyos/`）。

### 数据目录

| 内容 | 位置 |
| --- | --- |
| 数据目录（Windows） | `%APPDATA%\RavenChat` |
| 数据目录（macOS / Linux） | `~/.RavenChat` |
| 接收的文件 | `~/Downloads/RavenChat/received` |

可用环境变量 `RAVEN_DATA_DIR` 覆盖数据目录位置。

### 已知限制

- Linux 上桌宠为空实现，只有托盘与面板可用。
- 面板为失焦自动收起的浮动窗口（可钉住）。
- 文件全程载入内存，单份上限 64 MB。

### 许可

**GNU 通用公共许可证第 3 版**（`GPL-3.0-only`），全文见 [LICENSE](LICENSE)。

你可以自由使用、修改与再分发（含商业用途），但分发修改后的版本时，必须以 GPL-3.0 授权并公开完整的对应源代码；不提供任何担保。

**商标与品牌不在授权范围内。** GPL 授权的是代码，不包含 "RavenChat" 名称、渡鸦 LOGO、应用 / 托盘图标与桌宠形象。发布衍生版本请改名并替换这些品牌元素，详见 [TRADEMARK.md](TRADEMARK.md)。

在此次变更之前发布的版本按 MIT 授权，那些副本仍可继续按 MIT 使用。
