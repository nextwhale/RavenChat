//! 全局界面状态：响应式信号 + 持久化存储。
//!
//! NSH 的信号在主线程上创建，窗口内容闭包与托盘回调共享同一份；
//! 非响应式的东西（设置、联系人、窗口句柄）放在 `RefCell` 里。

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use raven_core::chatdb::{ChatDb, StoredMessage};
use raven_core::contacts::ChatContact;
use raven_core::i18n::Lang;
use raven_core::maindb::MainDb;
use raven_core::settings::Settings;
use raven_core::transfer::{MirrorPeer, PeerMirror};
use raven_core::webpeers::WebHub;
use nsh_core::element::desktop::WindowRef;
use nsh_core::prelude::*;

use crate::model::{Device, Platform};
use crate::pet::Skin;

/// 昵称上限（按字符算）
pub const NAME_LIMIT: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    People,
    Qr,
    Setup,
    /// 我的名片：头像、在线状态、昵称、IPv4/IPv6
    Profile,
    /// 和某个联系人的会话（发送文字/文件）
    Chat,
    /// 语言选择（设置页里点语言行进来）
    Lang,
    /// 阅后即焚时效选择（聊天页右上角时钟点进来）
    Ttl,
    /// 连接网段多选（设置页里点网段行进来）
    Subnets,
}

/// 出站消息的发送状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStatus {
    /// 已上屏，后台还在发（文件在等对方接收）
    Sending,
    /// 对方已收到 / 文件已传完
    Sent,
    /// 网络失败、被拒收或超时
    Failed,
    /// 对方明确拒收：整行换成一行灰色系统提示，不再当正常消息显示
    Rejected,
}

/// 一条消息的引用回复：目标行号 + 引用时截下的缩略文字
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyRef {
    pub id: u64,
    pub text: String,
}

/// 右键「URL 转二维码」浮窗：记住是哪条消息，锚点跟着那一行滚动
#[derive(Debug, Clone, PartialEq)]
pub struct UrlQrPopup {
    pub line_id: u64,
    pub url: String,
    pub anchor: nsh_core::element::ElementRef,
}

/// 会话里的一条记录
#[derive(Debug, Clone, PartialEq)]
pub struct ChatLine {
    pub outgoing: bool,
    pub text: String,
    pub at: std::time::Instant,
    /// 出站行的编号：后台线程靠它把结果对回这一行
    pub id: u64,
    pub status: LineStatus,
    /// 发给网页设备的消息 id（本机设备 id + 行号），接收端按它去重
    pub mid: String,
    /// Some 即文件消息：(文件名, 本地路径)，重试补发要用路径
    pub file: Option<(String, std::path::PathBuf)>,
    /// Some 即图片消息：落盘路径（缩略图与内置预览共用）
    pub img: Option<std::path::PathBuf>,
    /// 引用回复的是哪条消息
    pub reply: Option<ReplyRef>,
    /// 被查看的 Unix 毫秒时刻；0 = 还没看过，阅后即焚从这里起算
    pub viewed_at: i64,
    /// 已撤回：气泡换成一行灰色提示（文本消息仍可「重新编辑」）
    pub recalled: bool,
}

/// 等网页设备取走的出站消息：后台线程轮询宿主 `/api/acked` 判断送达
#[derive(Debug, Clone)]
struct PendingAck {
    ip: String,
    port: u16,
    web_id: String,
    seq: u64,
    mid: String,
    from: String,
    text: String,
    /// 图片消息的落盘路径（补发时重传图片；文字消息为 None）
    image: Option<std::path::PathBuf>,
    /// 已自动重试的次数
    attempts: u8,
    /// 本轮计时起点
    since: std::time::Instant,
}

/// 送达确认轮询间隔与单轮超时
const ACK_POLL: std::time::Duration = std::time::Duration::from_secs(2);
const ACK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// 图片消息的大小上限：3 MB
pub const IMAGE_MAX_BYTES: u64 = 3 * 1024 * 1024;
/// 一次最多一起发的图片数
pub const IMAGE_MAX_COUNT: usize = 10;
/// 撤回时限：发出后 3 分钟内才能撤回
pub const RECALL_WINDOW: std::time::Duration = std::time::Duration::from_secs(180);
/// 点开在线联系人主动同步名片的最小间隔：距上次同步不到这个时间就不重复请求
const PEER_SYNC_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// 解码好的缩略图：原始尺寸 + 縮到最长边 `side` 内的 RGBA 像素
#[derive(Debug, Clone, PartialEq)]
pub struct Thumb {
    /// 原图宽高（决定气泡的分档显示大小）
    pub width: u32,
    pub height: u32,
    /// 解码后的实际像素尺寸（最长边 ≤ 320 / 2048）
    pub side_w: u32,
    pub side_h: u32,
    pub rgba: Arc<[u8]>,
}

/// 输入框上方粘贴块里待发的一张图
#[derive(Debug, Clone, PartialEq)]
pub struct PendingImage {
    /// 落盘暂存的路径（发送与重试都用它）
    pub path: std::path::PathBuf,
    pub thumb: Rc<Thumb>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Messages,
    Contacts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContactLayout {
    #[default]
    Grid,
    List,
}

pub struct State {
    pub lang: Signal<Lang>,
    pub page: Signal<Page>,
    pub tab: Signal<Tab>,
    pub contact_layout: Signal<ContactLayout>,
    pub only_favorites: Signal<bool>,
    pub contact_filter: Signal<String>,
    pub dark: Signal<bool>,
    pub name: Signal<String>,
    /// 我的内置头像编号（0 = 昵称首字符）
    pub avatar: Signal<u8>,
    pub peers: Signal<Vec<Device>>,
    pub favorites: Signal<Vec<raven_core::contacts::Contact>>,
    /// 发过消息的联系人（持久化）：离线时也要出现在列表里，压灰显示
    pub chat_contacts: Signal<Vec<ChatContact>>,
    /// 每个联系人的阅后即焚时效（分钟）：0 = 关闭
    pub ttls: Signal<HashMap<String, u64>>,
    /// 连接网段：探测出的候选（设置页展示与勾选）
    pub subnet_candidates: Signal<Vec<String>>,
    /// 候选网段探测进行中
    pub subnets_probing: Signal<bool>,
    /// 探测线程的结果通道；500ms 轮询回填 signal
    subnet_rx: RefCell<Option<std::sync::mpsc::Receiver<Vec<String>>>>,
    pub unread: Signal<u32>,
    /// 每个联系人的未读数：会话列表的红点角标，打开对应会话才清零
    pub unread_by: Signal<HashMap<String, u32>>,
    /// 托盘图标明暗闪烁的相位（有未读/待确认文件时每 600ms 翻转）
    pub flash: Signal<bool>,
    pub pet: Signal<bool>,
    pub accepting: Signal<bool>,
    /// 主面板钉住：不随失焦自动收起
    pub pinned: Signal<bool>,
    pub skin: Signal<Skin>,
    pub ring: Signal<bool>,
    /// 当前会话的联系人 id
    pub active: Signal<Option<String>>,
    /// 当前会话的记录（界面上只看这一份）
    pub lines: Signal<Vec<ChatLine>>,
    /// 发送成功后 `set` 一次，让输入框重建来清空
    pub clear_tick: Signal<u32>,
    /// 语言下拉是否展开
    pub settings: RefCell<Settings>,
    /// 主数据库（设置、收藏、聊天联系人）；打不开就只在本进程里
    main_db: Option<MainDb>,
    /// 聊天记录 SQLite（只放消息）；打不开就只在内存里
    chats_db: Option<ChatDb>,
    /// 网页设备接入：/api/hello 注册进来，发现线程捎带广播、/api/push 暂存消息
    web_hub: WebHub,
    /// 发现表的镜像：H5 的 /api/peers 列表与 /api/relay 代转发靠它
    peer_mirror: PeerMirror,
    /// 网页端点过星：新一轮泵循环把收藏从主库重载回来（桌面端界面同步）
    fav_dirty: Arc<AtomicBool>,
    /// 设置改动待落盘（输入框逐字改时不立刻写盘）
    pub dirty: Cell<bool>,
    /// 面板窗口句柄；打开后常驻，托盘点击只做定位与显示/隐藏
    pub panel: RefCell<Option<WindowRef>>,
    /// 面板最近一次的左上角（屏幕坐标，points）
    pub panel_at: Cell<Option<(f32, f32)>>,
    /// 最近一次托盘点击拿到的图标位置（x, y, w, h，points）；
    /// 非托盘入口打开面板时靠它把面板贴回托盘处
    pub tray_anchor: Cell<Option<(f32, f32, f32, f32)>>,
    /// 面板最近一次显示的时刻：刚弹出时的失焦事件要忽略
    pub shown_at: Cell<Option<std::time::Instant>>,
    /// macOS：面板这次显示时的前台 App 标识。菜单栏 App 收不到 resignKey，
    /// 失焦只能靠「前台换了 App」判断（Cmd+Tab、点别的窗口都算）
    #[cfg(target_os = "macos")]
    frontmost_at_show: RefCell<Option<String>>,
    /// 输入框里还没提交的昵称：逐字输入时不写设置、不广播信号
    name_draft: RefCell<Option<String>>,
    /// 局域网发现（UDP 广播）；端口被占时为 None，界面只显示空列表
    discovery: Option<raven_core::discovery::Discovery>,
    /// 每个联系人最近一次点开会话主动同步名片的时刻（10s 内不重复请求）
    peer_synced_at: RefCell<HashMap<String, std::time::Instant>>,
    /// 收件箱：手机/别的设备发来的文字与文件（后台线程写）
    inbox: raven_core::transfer::Inbox,
    /// 界面上的收件列表（最新在前）
    pub received: Signal<Vec<raven_core::transfer::Item>>,
    /// 待确认的文件提议（传输线程写，界面读）
    offers: raven_core::transfer::Offers,
    /// 界面上的待确认列表
    pub pending: Signal<Vec<raven_core::transfer::Offer>>,
    /// 文件接收提示窗口句柄
    pub offer_window: RefCell<Option<WindowRef>>,
    /// 已经看过的条数，用来算未读
    seen: Cell<usize>,
    /// 会话记录改动计数：history 是普通 RefCell 不触发重绘，
    /// 会话列表靠读它建立订阅，收发消息才会刷新列表
    conv_tick: Signal<u32>,
    /// 手机端/传输服务句柄：只为了 drop 时停线程
    _web: Option<raven_core::transfer::Server>,
    /// 每个联系人的会话记录
    history: RefCell<HashMap<String, Vec<ChatLine>>>,
    /// 会话输入框的暂存文本：逐字输入不重绘，发送后才清空
    draft: RefCell<String>,
    /// 会话里最近一次选中的文字：右键「复制」时优先用它
    selection: RefCell<String>,
    /// 当前的回复状态（输入框顶部那条引用）
    pub reply: Signal<Option<ReplyRef>>,
    /// 右键「URL 转二维码」的浮窗（None = 收起）
    pub url_qr: Signal<Option<UrlQrPopup>>,
    /// 每个会话各自的输入草稿（切联系人/隐藏面板后回来不丢）
    drafts: RefCell<HashMap<String, String>>,
    /// 每个会话各自的待发图片
    pendings: RefCell<HashMap<String, Vec<PendingImage>>>,
    /// 进设置页之前的页面（设置按钮再点一次回这里）
    page_prev: RefCell<Page>,
    /// 输入框上方粘贴块里待一起发送的图片（≤10 张，每张 ≤3MB）
    pub pending_images: Signal<Vec<PendingImage>>,
    /// 聊天页输入区上方的一次性提示（图片超限等），几秒后自动消失
    pub notice: Signal<Option<String>>,
    /// 内置图片预览正在看的图（None = 预览窗收起）
    pub image_view: Signal<Option<std::path::PathBuf>>,
    /// 图片预览窗口句柄；开着时重复打开只换内容
    img_window: RefCell<Option<WindowRef>>,
    /// 缩略图缓存：同一路径只解码一次
    thumbs: RefCell<HashMap<std::path::PathBuf, Rc<Thumb>>>,
    /// 预览用的大图缓存：同一路径只解码一次（最长边 ≤ 2048）
    previews: RefCell<HashMap<std::path::PathBuf, Rc<Thumb>>>,
    /// 每行消息的引用锚点：点引用块时滚动回原消息
    line_refs: RefCell<HashMap<u64, nsh_core::element::ElementRef>>,
    /// 会话滚动容器的锚点：新消息进来时滚到底
    chat_scroll: RefCell<Option<nsh_core::element::ElementRef>>,
    /// 上次渲染时的行数
    chat_len: Cell<usize>,
    /// 每次清空草稿 +1：输入框靠它的奇偶换嵌套结构强制重挂载
    /// （NSH 的 default_value 只在节点首挂载时生效，复用节点不会刷新文本）
    pub rebuild_key: Cell<u64>,
    /// 下一条出站消息的编号
    line_seq: Cell<u64>,
    /// 后台发送线程回填的结果：行 id → 状态，界面轮询消费
    send_results: Arc<std::sync::Mutex<HashMap<u64, LineStatus>>>,
    /// 发往网页设备、还没确认送达的消息：行 id → 上下文
    pending_acks: Arc<std::sync::Mutex<HashMap<u64, PendingAck>>>,
    /// 文件拖到宠物上：暂存路径，等松手时判定目标联系人
    drag_files: RefCell<Option<Vec<std::path::PathBuf>>>,
    /// 拖拽时环形展示的联系人（下标与头像一一对应，松手按它取目标）
    drag_peers: RefCell<Vec<Device>>,
    /// 系统文件选择框正开着：它抢走键盘焦点不算「点到别处」，面板别跟着收起
    pub file_picking: Cell<bool>,
    /// 系统截图工具正开着：同样别因为失焦把聊天面板收起来
    screenshot_busy: Cell<bool>,
}

impl State {
    fn new() -> Self {
        let main_db = MainDb::open(&MainDb::default_path())
            .map_err(|err| log::warn!("主数据库没打开（{err}），设置与联系人不落盘"))
            .ok();

        // 旧版 JSON 数据一次性导入（表里有数据就跳过）
        if let Some(db) = main_db.as_ref() {
            db.import_legacy_json(&raven_core::settings::app_dir());
        }

        let mut settings = main_db
            .as_ref()
            .and_then(MainDb::load_settings)
            .unwrap_or_default();

        // 端到端加密密钥对：首次启动生成，之后一直用同一对
        if settings.crypto_sk.is_empty() || settings.crypto_pk.is_empty() {
            let (sk, pk) = raven_core::crypto::keypair();
            settings.crypto_sk = sk;
            settings.crypto_pk = pk;

            if let Some(db) = main_db.as_ref() {
                let _ = db.save_settings(&settings);
            }
        }

        // 收件目录标准化：~/Downloads/RavenChat/received（两平台一致）。
        // 旧版默认是 下载目录/轻传、下载目录/LightSend 或 下载目录/Raven（无 received 子目录），
        // 设置迁到新目录，旧目录里的散文件也搬过去；用户自定义过的目录不动
        let std_dir = raven_core::settings::default_download_dir();
        let legacy_dirs = raven_core::settings::legacy_download_dirs();
        let named_legacy = settings
            .download_dir
            .file_name()
            .and_then(|name| name.to_str())
            == Some("轻传");
        let mut migrated = false;

        if settings.download_dir != std_dir && (named_legacy || legacy_dirs.contains(&settings.download_dir)) {
            migrated = true;
            let _ = std::fs::create_dir_all(&std_dir);

            // 迁移来源：配置指向的旧目录 + 两个已知旧默认目录（去重）
            let mut sources = legacy_dirs.clone();

            if named_legacy && !sources.contains(&settings.download_dir) {
                sources.push(settings.download_dir.clone());
            }

            for source in &sources {
                let Ok(entries) = std::fs::read_dir(source) else {
                    continue;
                };

                for entry in entries.flatten() {
                    let path = entry.path();

                    if !path.is_file() {
                        continue;
                    }

                    let Some(name) = path.file_name() else {
                        continue;
                    };

                    // 同名不覆盖：名字后面追加序号
                    let stem = path.file_stem().unwrap_or_default().to_os_string();
                    let ext = path.extension().map(|value| value.to_os_string());
                    let mut target = std_dir.join(name);
                    let mut seq = 1;

                    while target.exists() {
                        let mut renamed = stem.clone();
                        renamed.push(format!(" ({seq})"));

                        if let Some(ext) = &ext {
                            renamed.push(".");
                            renamed.push(ext);
                        }

                        target = std_dir.join(renamed);
                        seq += 1;
                    }

                    if std::fs::rename(&path, &target).is_ok() {
                        log::info!("旧收件文件迁移：{} -> {}", path.display(), target.display());
                    }
                }
            }

            settings.download_dir = std_dir;

            if let Some(db) = main_db.as_ref() {
                let _ = db.save_settings(&settings);
            }
        }

        let favorites = main_db
            .as_ref()
            .map(MainDb::load_contacts)
            .unwrap_or_default();
        let chat_contacts = main_db
            .as_ref()
            .map(MainDb::load_chats)
            .unwrap_or_default();
        let ttls: HashMap<String, u64> = main_db
            .as_ref()
            .map(|db| {
                db.load_ttls()
                    .into_iter()
                    .map(|(id, minutes)| (id, minutes.max(0) as u64))
                    .collect()
            })
            .unwrap_or_default();
        let web_hub = WebHub::new();

        let skin = std::env::args()
            .find_map(|arg| arg.strip_prefix("--skin=").map(Skin::from_key))
            .unwrap_or_else(|| Skin::from_key(&settings.pet_skin));

        let discovery = raven_core::discovery::Discovery::start(
            &settings.device_id,
            &settings.device_name,
            platform_key(),
            raven_core::transfer::PORT,
            settings.accepting,
            &settings.crypto_pk,
            settings.avatar_id,
            settings.subnets.clone(),
        )
        .map_err(|err| log::warn!("局域网发现没起来（{err}），联系人列表会是空的"))
        .ok();

        // 手机扫码就是打这个端口，没起来等于二维码点开是空白
        let inbox = raven_core::transfer::inbox();
        let offers = raven_core::transfer::offers();
        let peer_mirror = raven_core::transfer::mirror();
        // 会话公钥解析：接收密文时按发送方 id 从发现表取公钥；缺了由接收端向发送方现拉
        let pk_lookup: raven_core::transfer::PkLookup = {
            let discovery = discovery.clone();

            std::sync::Arc::new(move |id: &str| {
                discovery.as_ref().and_then(|d| d.pk_of(id))
            })
        };

        // 网页端「收藏」：和桌面端共用 main.db 的 contacts 表。
        // 另开一条连接（WAL，短写），切完置脏标记让泵循环重载界面上的收藏
        let fav_dirty = Arc::new(AtomicBool::new(false));
        let fav_toggle: raven_core::transfer::FavToggle = {
            let dirty = Arc::clone(&fav_dirty);

            Arc::new(move |peer_id: &str, name: &str| {
                let db = MainDb::open(&MainDb::default_path()).ok()?;
                // 网页端不带头像，先记 0，桌面端下一轮同步会补上
                let fav = db.toggle_favorite(peer_id, name, 0).ok()?;

                dirty.store(true, Ordering::Relaxed);

                Some(fav)
            })
        };

        let web = raven_core::transfer::serve(
            Arc::clone(&inbox),
            Arc::clone(&offers),
            web_hub.clone(),
            peer_mirror.clone(),
            settings.download_dir.clone(),
            raven_core::transfer::PORT,
            // 本机密钥对：桌面 E2E 解密 + 网页设备加密下发共用
            (!settings.crypto_sk.is_empty()).then(|| raven_core::transfer::CryptoKeys {
                sk: settings.crypto_sk.clone(),
                pk: settings.crypto_pk.clone(),
            }),
            settings.device_id.clone(),
            pk_lookup,
            fav_toggle,
        )
        .map_err(|err| log::warn!("传输服务没起来（{err}），手机扫码会连不上"))
        .ok();

        if let Some(ip) = raven_core::naming::local_ipv4() {
            log::info!("手机端入口：http://{ip}:{}/m", raven_core::transfer::PORT);
        }

        let send_results: Arc<std::sync::Mutex<HashMap<u64, LineStatus>>> =
            Arc::new(std::sync::Mutex::new(HashMap::new()));
        let pending_acks: Arc<std::sync::Mutex<HashMap<u64, PendingAck>>> =
            Arc::new(std::sync::Mutex::new(HashMap::new()));

        // 送达确认：网页设备的消息靠手机轮询取走，这里替发送端盯着宿主的 acked 游标
        {
            let pending = Arc::clone(&pending_acks);
            let results = Arc::clone(&send_results);

            std::thread::Builder::new()
                .name("raven-ack".into())
                .spawn(move || loop {
                    std::thread::sleep(ACK_POLL);

                    let entries: Vec<(u64, PendingAck)> = match pending.lock() {
                        Ok(map) => map.iter().map(|(k, v)| (*k, v.clone())).collect(),
                        Err(_) => continue,
                    };

                    for (line_id, mut ack) in entries {
                        if raven_core::transfer::query_acked(&ack.ip, ack.port, &ack.web_id, ack.seq)
                        {
                            if let Ok(mut map) = results.lock() {
                                map.insert(line_id, LineStatus::Sent);
                            }
                            if let Ok(mut map) = pending.lock() {
                                map.remove(&line_id);
                            }
                            continue;
                        }

                        if ack.since.elapsed() < ACK_TIMEOUT {
                            continue;
                        }

                        if ack.attempts == 0 {
                            // 超时未达：同 id 补发一次，手机侧按 id 去重不会重复上屏
                            let resent = match &ack.image {
                                Some(path) => {
                                    let name = path
                                        .file_name()
                                        .map(|name| name.to_string_lossy().to_string())
                                        .unwrap_or_default();

                                    raven_core::transfer::send_image_web(
                                        &ack.ip,
                                        ack.port,
                                        &ack.web_id,
                                        &ack.mid,
                                        &ack.from,
                                        &name,
                                        path,
                                    )
                                }
                                None => raven_core::transfer::send_text_web(
                                    &ack.ip,
                                    ack.port,
                                    &ack.web_id,
                                    &ack.mid,
                                    &ack.from,
                                    &ack.text,
                                ),
                            };

                            match resent {
                                Ok(seq) => {
                                    log::info!("{}/{} 未确认送达，补发一次", ack.web_id, ack.mid);
                                    ack.seq = seq;
                                    ack.attempts = 1;
                                    ack.since = std::time::Instant::now();

                                    if let Ok(mut map) = pending.lock() {
                                        map.insert(line_id, ack);
                                    }
                                }
                                Err(err) => {
                                    log::warn!("补发失败：{err}");
                                    if let Ok(mut map) = results.lock() {
                                        map.insert(line_id, LineStatus::Failed);
                                    }
                                    if let Ok(mut map) = pending.lock() {
                                        map.remove(&line_id);
                                    }
                                }
                            }
                        } else {
                            // 补发也没确认：置失败，界面上出重试按钮
                            if let Ok(mut map) = results.lock() {
                                map.insert(line_id, LineStatus::Failed);
                            }
                            if let Ok(mut map) = pending.lock() {
                                map.remove(&line_id);
                            }
                        }
                    }
                })
                .ok();
        }

        let chats_db = ChatDb::open(&ChatDb::default_path())
            .map_err(|err| log::warn!("聊天记录库没打开（{err}），本次记录只在内存里"))
            .ok();

        let (history, line_seq) = match chats_db.as_ref().map(ChatDb::load) {
            Some(Ok(rows)) => load_history(rows),
            Some(Err(err)) => {
                log::warn!("聊天记录读取失败：{err}");
                (HashMap::new(), 1)
            }
            None => (HashMap::new(), 1),
        };

        Self {
            lang: signal(resolve_lang(&settings)),
            page: signal(Page::People),
            tab: signal(Tab::Messages),
            contact_layout: signal(ContactLayout::Grid),
            only_favorites: signal(false),
            contact_filter: signal(String::new()),
            dark: signal(settings.dark),
            name: signal(settings.device_name.clone()),
            avatar: signal(settings.avatar_id),
            peers: signal(Vec::new()),
            favorites: signal(favorites),
            chat_contacts: signal(chat_contacts),
            ttls: signal(ttls),
            subnet_candidates: signal(Vec::new()),
            subnets_probing: signal(false),
            subnet_rx: RefCell::new(None),
            unread: signal(0),
            unread_by: signal(HashMap::new()),
            flash: signal(false),
            pet: signal(settings.pet_enabled),
            accepting: signal(settings.accepting),
            pinned: signal(settings.panel_pinned),
            skin: signal(skin),
            ring: signal(false),
            main_db,
            chats_db,
            web_hub,
            peer_mirror,
            fav_dirty,
            settings: RefCell::new(settings),
            dirty: Cell::new(migrated),
            panel: RefCell::new(None),
            panel_at: Cell::new(None),
            tray_anchor: Cell::new(None),
            shown_at: Cell::new(None),
            #[cfg(target_os = "macos")]
            frontmost_at_show: RefCell::new(None),
            name_draft: RefCell::new(None),
            discovery,
            peer_synced_at: RefCell::new(HashMap::new()),
            inbox,
            received: signal(Vec::new()),
            offers,
            pending: signal(Vec::new()),
            offer_window: RefCell::new(None),
            seen: Cell::new(0),
            conv_tick: signal(0),
            _web: web,
            active: signal(None),
            lines: signal(Vec::new()),
            clear_tick: signal(0),
            history: RefCell::new(history),
            draft: RefCell::new(String::new()),
            selection: RefCell::new(String::new()),
            reply: signal(None),
            url_qr: signal(None),
            drafts: RefCell::new(HashMap::new()),
            pendings: RefCell::new(HashMap::new()),
            page_prev: RefCell::new(Page::People),
            pending_images: signal(Vec::new()),
            notice: signal(None),
            image_view: signal(None),
            img_window: RefCell::new(None),
            thumbs: RefCell::new(HashMap::new()),
            previews: RefCell::new(HashMap::new()),
            line_refs: RefCell::new(HashMap::new()),
            chat_scroll: RefCell::new(None),
            chat_len: Cell::new(0),
            rebuild_key: Cell::new(0),
            line_seq: Cell::new(line_seq),
            send_results,
            pending_acks,
            drag_files: RefCell::new(None),
            drag_peers: RefCell::new(Vec::new()),
            file_picking: Cell::new(false),
            screenshot_busy: Cell::new(false),
        }
    }

    /// 把发现表同步到界面信号；只在真变了的时候写，避免每轮重绘
    pub fn refresh_peers(&self) {
        // 网页端点过星：收藏在主库改了，这里重载成界面状态
        if self.fav_dirty.swap(false, Ordering::Relaxed) {
            if let Some(db) = self.main_db.as_ref() {
                self.favorites.set(db.load_contacts());
            }
        }

        let Some(discovery) = self.discovery.as_ref() else {
            return;
        };

        // 本机扫码接入的网页设备要捎带进广播，全网才看得到
        discovery.set_web_peers(self.web_hub.active());

        let peers: Vec<Device> = discovery.peers().into_iter().map(Device::from).collect();

        // 对方改名/换头像后，跟着广播（或活跃会话心跳）的节奏落进本地联系人，
        // 离线时仍能显示最新的名字与头像；不做即时推送。
        self.sync_contact_identity(&peers);

        // 正在聊天的对端走单播名片心跳保持 5s 新鲜（网页设备没有自己的 ip，走宿主 hello）
        let chat_ip = self.active.get_untracked().and_then(|id| {
            peers
                .iter()
                .find(|p| p.id == id)
                .filter(|p| p.online && !p.platform.is_web())
                .and_then(|p| p.ip.parse().ok())
        });
        discovery.set_active_chat(chat_ip);

        // 同步镜像给 H5：/api/peers 列表 + /api/relay 代转发查地址
        let favorites = self.favorites.get_untracked();
        let mut mirror_list: Vec<MirrorPeer> = peers
            .iter()
            .map(|p| MirrorPeer {
                id: p.id.clone(),
                name: p.name.clone(),
                platform: p.platform.key().to_owned(),
                ip: p.ip.clone(),
                port: p.port,
                online: p.online,
                fav: favorites.iter().any(|c| c.peer_id == p.id),
            })
            .collect();

        // 桌面端会把离线聊天联系人压灰显示，H5 拿同一份：补进镜像
        {
            let known: std::collections::HashSet<String> =
                mirror_list.iter().map(|m| m.id.clone()).collect();

            for c in self.chat_contacts.get_untracked() {
                if !known.contains(&c.peer_id) {
                    mirror_list.push(MirrorPeer {
                        id: c.peer_id.clone(),
                        name: c.name.clone(),
                        platform: c.platform.clone(),
                        ip: String::new(),
                        port: 0,
                        online: false,
                        fav: favorites.iter().any(|f| f.peer_id == c.peer_id),
                    });
                }
            }
        }
        // 宿主自己也进镜像：手机能把「被扫码的电脑」当联系人聊天，
        // relay 发回本机 /api/text，消息落本机收件箱
        {
            let settings = self.settings.borrow();
            let platform = if cfg!(target_os = "macos") {
                "mac"
            } else if cfg!(target_os = "linux") {
                "linux"
            } else {
                "windows"
            };

            mirror_list.insert(
                0,
                MirrorPeer {
                    id: settings.device_id.clone(),
                    name: settings.device_name.clone(),
                    platform: platform.to_owned(),
                    ip: raven_core::naming::local_ipv4()
                        .map(|ip| ip.to_string())
                        .unwrap_or_default(),
                    port: raven_core::transfer::PORT,
                    online: true,
                    fav: favorites.iter().any(|c| c.peer_id == settings.device_id),
                },
            );
        }
        raven_core::transfer::set_mirror(&self.peer_mirror, mirror_list);

        if !same_peers(&self.peers.get_untracked(), &peers) {
            self.peers.set(peers);
        }
    }

    /// 广播/心跳里的昵称与头像变更同步到本地联系人（收藏 + 聊天联系人）。
    /// 只在发现表刷新时做，频率跟随广播，不做即时推送。
    fn sync_contact_identity(&self, peers: &[Device]) {
        let Some(db) = self.main_db.as_ref() else {
            return;
        };

        let favorites = self.favorites.get_untracked();
        let chats = self.chat_contacts.get_untracked();
        let mut changed = false;

        for peer in peers.iter().filter(|peer| peer.online && !peer.name.is_empty()) {
            let differs = |name: &str, avatar: u8| name != peer.name || avatar != peer.avatar;
            let known = favorites.iter().any(|contact| {
                contact.peer_id == peer.id && differs(&contact.name, contact.avatar)
            }) || chats.iter().any(|chat| {
                chat.peer_id == peer.id && differs(&chat.name, chat.avatar)
            });

            if !known {
                continue;
            }

            match db.sync_contact_identity(&peer.id, &peer.name, peer.avatar) {
                Ok(true) => changed = true,
                Ok(false) => {}
                Err(err) => log::warn!("联系人信息同步失败：{err}"),
            }
        }

        if changed {
            self.favorites.set(db.load_contacts());
            self.chat_contacts.set(db.load_chats());
        }
    }

    /// 把收件箱同步到界面；新到一个就加未读数
    pub fn refresh_inbox(&self) {
        let Ok(items) = self.inbox.lock() else {
            return;
        };

        if items.len() == self.received.get_untracked().len() {
            return;
        }

        let snapshot = items.clone();
        let total = snapshot.len();
        let fresh = total.saturating_sub(self.received.get_untracked().len());

        drop(items);

        // 面板正开着就说明人在看：新到的消息直接算已读，别再冒泡闪托盘
        let visible = self
            .panel
            .borrow()
            .as_ref()
            .and_then(|panel| panel.state().map(|state| state.visible))
            .unwrap_or(false);

        // 新来的按联系人记进会话记录（手机发的挂在 "phone" 下）
        for item in snapshot.iter().take(fresh) {
            let device_id = if item.from_id.is_empty() {
                "phone".to_owned()
            } else {
                item.from_id.clone()
            };

            // 撤回通知：把对方那条消息清掉换提示，不新增消息、不算未读
            if item.kind == raven_core::transfer::Kind::Recall {
                self.apply_recall(&device_id, &item.text);
                continue;
            }

            // 图片文件：挪进 received 相邻的 cache/imgs，按图片消息上屏
            let img_path = match item.kind {
                raven_core::transfer::Kind::File
                    if raven_core::settings::is_image_path(&item.path.clone().unwrap_or_default()) =>
                {
                    self.take_image_into_cache(item.path.clone().unwrap_or_default())
                }
                _ => None,
            };

            self.push_line(
                &device_id,
                ChatLine {
                    outgoing: false,
                    file: match (item.kind, img_path.is_none()) {
                        (raven_core::transfer::Kind::File, true) => Some((
                            item.text.clone(),
                            item.path.clone().unwrap_or_default(),
                        )),
                        _ => None,
                    },
                    img: img_path,
                    text: item.text.clone(),
                    at: item.at,
                    id: self.next_line_id(),
                    status: LineStatus::Sent,
                    mid: item.mid.clone(),
                    reply: None,
                    viewed_at: 0,
                    recalled: false,
                },
            );

            // 有设备号的记成聊天联系人；平台查在线表，查不到留空（不覆盖旧记录）
            if !item.from_id.is_empty() {
                let platform = self
                    .peers
                    .get_untracked()
                    .into_iter()
                    .find(|peer| peer.id == item.from_id)
                    .map(|peer| peer.platform.key())
                    .unwrap_or_default();

                self.record_chat(&item.from_id, &item.from, platform);
            }

            // 别人发来的消息：正开着这个人的会话才算已读，
            // 否则记到会话列表的红点角标上
            let viewing = visible
                && self.active.get_untracked().as_deref() == Some(device_id.as_str());

            if !viewing {
                let mut counts = self.unread_by.get_untracked();
                *counts.entry(device_id.clone()).or_insert(0) += 1;
                self.unread_by.set(counts);
            }
        }

        // 撤回通知不算未读：统计时把这类控制消息剔除
        let silent = snapshot
            .iter()
            .filter(|item| item.kind == raven_core::transfer::Kind::Recall)
            .count();

        self.received.set(snapshot);

        if visible {
            self.seen.set(total - silent);
        }

        self.unread.set(
            total
                .saturating_sub(silent)
                .saturating_sub(self.seen.get())
                .min(99) as u32,
        );
    }

    /// 把待确认的文件提议同步到界面；只在真变了的时候写
    pub fn refresh_offers(&self) {
        let snapshot = raven_core::transfer::pending(&self.offers);

        if same_offers(&self.pending.get_untracked(), &snapshot) {
            return;
        }

        self.pending.set(snapshot);
    }

    /// 点「接收」：发送方轮询到后开始上传
    pub fn accept_offer(&self, id: &str) {
        raven_core::transfer::decide(&self.offers, id, true);
        self.refresh_offers();
    }

    /// 点「拒绝」：发送方放弃本次上传
    pub fn reject_offer(&self, id: &str) {
        raven_core::transfer::decide(&self.offers, id, false);
        self.refresh_offers();
    }

    /// 记录/刷新聊天联系人（发过或收到过消息都要记，离线时灰色展示）
    fn record_chat(&self, id: &str, name: &str, platform: &str) {
        if id.is_empty() || id == "phone" {
            return;
        }

        let Some(db) = self.main_db.as_ref() else {
            return;
        };

        if let Err(err) = db.upsert_chat(id, name, platform) {
            log::warn!("聊天联系人落盘失败：{err}");
        }

        self.chat_contacts.set(db.load_chats());
    }

    /// 打开和某个联系人的会话：草稿与待发图按联系人各自保存，
    /// 切回来还能接着写；面板隐藏再打开也不丢
    pub fn open_chat(&self, device_id: &str) {
        // 先把当前会话的草稿存起来
        if let Some(current) = self.active.get_untracked() {
            self.drafts
                .borrow_mut()
                .insert(current.clone(), self.draft.borrow().clone());
            self.pendings
                .borrow_mut()
                .insert(current, self.pending_images.get_untracked());
        }

        self.active.set(Some(device_id.to_owned()));
        self.page.set(Page::Chat);
        self.url_qr.set(None);

        // 换上这个会话自己的草稿；换人必然要重挂输入框（default_value 只在挂载时生效）
        let draft = self.drafts.borrow().get(device_id).cloned().unwrap_or_default();
        let images = self
            .pendings
            .borrow()
            .get(device_id)
            .cloned()
            .unwrap_or_default();
        self.draft.replace(draft);
        self.pending_images.set(images);
        self.rebuild_key.set(self.rebuild_key.get() + 1);
        self.clear_tick
            .set(self.clear_tick.get_untracked().wrapping_add(1));

        self.reply.set(None);
        self.notice.set(None);
        self.chat_len.set(0);
        self.show_lines(device_id);
        self.mark_viewed(device_id);
        self.mark_inbox_seen();

        // 在线联系人：准备对话前主动要一次对方最新广播，回包后同步到本机状态
        self.query_online_peer(device_id);

        // 会话列表上这个人的未读红点清零
        let mut counts = self.unread_by.get_untracked();

        if counts.remove(device_id).is_some() {
            self.unread_by.set(counts);
        }
    }

    /// 点开在线联系人准备对话：主动向对方要一次最新名片（广播内容）。
    /// 请求前先看最近一次同步时间：不到 10s 就不再重复请求；
    /// 回包由发现线程写进在线表，这里补一次提前刷新，把最新名字/头像同步到
    /// 发现表信号与本地联系人（收藏 + 聊天联系人）。
    fn query_online_peer(&self, device_id: &str) {
        let Some(discovery) = self.discovery.as_ref() else {
            return;
        };
        let Some(peer) = self
            .peers
            .get_untracked()
            .into_iter()
            .find(|peer| peer.id == device_id && peer.online)
        else {
            return;
        };
        let Ok(ip) = peer.ip.parse::<std::net::Ipv4Addr>() else {
            return;
        };

        // 最近一次同步距今不到 10s：跳过本次请求
        let now = std::time::Instant::now();
        if !peer_sync_due(self.peer_synced_at.borrow().get(device_id).copied(), now) {
            return;
        }

        if !discovery.query_peer(ip) {
            return;
        }

        self.peer_synced_at.borrow_mut().insert(device_id.to_owned(), now);

        // 对方通常几十毫秒内回包：提前刷新一次，不用等 500ms 泵
        let state = crate::state::state();
        nsh_core::element::set_timeout(std::time::Duration::from_millis(250), move || {
            state.refresh_peers();
        });
    }

    /// 关闭会话回到列表
    pub fn close_chat(&self) {
        // 草稿留在存档里，下次打开还能接着写
        if let Some(current) = self.active.get_untracked() {
            self.drafts
                .borrow_mut()
                .insert(current.clone(), self.draft.borrow().clone());
            self.pendings
                .borrow_mut()
                .insert(current, self.pending_images.get_untracked());
        }

        self.active.set(None);
        self.page.set(Page::People);
        self.reply.set(None);
        self.url_qr.set(None);
        self.chat_len.set(0);
    }

    /// 顶栏设置按钮：进设置页 / 再点一次回原来的页面
    pub fn toggle_setup(&self) {
        if self.page.get_untracked() == Page::Setup {
            let back = self.page_prev.borrow().clone();
            self.page.set(back);
        } else {
            *self.page_prev.borrow_mut() = self.page.get_untracked();
            self.page.set(Page::Setup);
        }
    }

    /// 当前会话的联系人；离线收藏和手机会话也要能打开历史消息。
    pub fn active_peer(&self) -> Option<Device> {
        let id = self.active.get_untracked()?;

        self.peer_by_id(&id)
    }

    /// 按 id 找联系人：在线表优先，查不到退到聊天联系人
    fn peer_by_id(&self, id: &str) -> Option<Device> {
        if let Some(peer) = self
            .peers
            .get_untracked()
            .into_iter()
            .find(|peer| peer.id == id)
        {
            return Some(peer);
        }

        let chat = self
            .chat_contacts
            .get_untracked()
            .into_iter()
            .find(|contact| contact.peer_id == id);
        let name = match chat.as_ref().map(|contact| contact.name.clone()) {
            Some(name) if !name.is_empty() => name,
            _ => self.resolve_name(id),
        };
        let avatar = chat.as_ref().map(|contact| contact.avatar).unwrap_or(0);
        let platform = chat
            .map(|contact| Platform::from_key(&contact.platform))
            .unwrap_or(Platform::Windows);

        Some(Device {
            id: id.to_owned(),
            name,
            platform,
            ip: String::new(),
            port: 0,
            pk: String::new(),
            avatar,
            trusted: false,
            online: false,
            seen_secs: 0,
        })
    }

    pub fn draft_text(&self) -> String {
        self.draft.borrow().clone()
    }

    pub fn set_draft(&self, text: String) {
        self.draft.replace(text);
    }

    /// 记录会话里选中的文字（右键「复制」用）
    pub fn set_selection(&self, text: String) {
        self.selection.replace(text);
    }

    /// 当前选中的文字（右键判断「选中的链接」用）
    pub fn selected_text(&self) -> String {
        self.selection.borrow().trim().to_owned()
    }

    /// 右键「复制」：优先复制选中的片段，没选中就复制整条
    pub fn copy_text(&self, whole: &str) {
        let selected = self.selection.borrow().trim().to_owned();
        let text = if selected.is_empty() {
            whole.to_owned()
        } else {
            selected
        };

        drop(nsh_core::element::set_clipboard(text));
    }

    /// 右键「复制图片」：把消息图片写进系统剪贴板，可在本应用输入框和其它应用粘贴。
    /// Windows 后端只收 PNG data: URI，所以先把非 PNG 统一重编码成 PNG。
    pub fn copy_image(&self, path: &std::path::Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };

        let png = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            bytes
        } else {
            let Ok(decoded) = image::load_from_memory(&bytes) else {
                return false;
            };
            let mut out = Vec::new();
            if decoded
                .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
                .is_err()
            {
                return false;
            }
            out
        };

        let uri = nsh_core::platform::clipboard::data_uri("image/png", &png);
        nsh_core::element::set_clipboard_image(uri);
        true
    }

    /// 右键「复制路径」：复制文件/图片消息落盘后的绝对路径
    pub fn copy_path(&self, path: &std::path::Path) {
        let text = path.to_string_lossy().into_owned();
        drop(nsh_core::element::set_clipboard(text));
    }

    /// 右键「URL 转二维码」：浮窗锚在原来那条消息行上
    pub fn show_url_qr(&self, url: String, line_id: u64) {
        let Some(anchor) = self.line_refs.borrow().get(&line_id).copied() else {
            return;
        };

        self.url_qr.set(Some(UrlQrPopup {
            line_id,
            url,
            anchor,
        }));
    }

    /// 关掉二维码浮窗；`for_line` 用于消息被删/撤回时只关对应的那个
    pub fn close_url_qr(&self) {
        self.url_qr.set(None);
    }

    pub fn close_url_qr_for(&self, line_id: u64) {
        if self
            .url_qr
            .get_untracked()
            .as_ref()
            .is_some_and(|popup| popup.line_id == line_id)
        {
            self.url_qr.set(None);
        }
    }

    /// 右键「回复」：记下要引用的消息；图片消息引用成「[图片]」
    pub fn set_reply(&self, line: &ChatLine) {
        let text: String = if line.text.is_empty() && line.img.is_some() {
            raven_core::i18n::tr(self.lang.get())
                .preview_image_tag
                .to_owned()
        } else {
            line.text.chars().take(80).collect()
        };

        self.reply.set(Some(ReplyRef { id: line.id, text }));
    }

    pub fn clear_reply(&self) {
        self.reply.set(None);
    }

    /// 消息列表重建时登记每行的锚点，供引用块跳转
    pub fn register_line_ref(&self, id: u64, element: nsh_core::element::ElementRef) {
        self.line_refs.borrow_mut().insert(id, element);
    }

    /* ---------- 阅后即焚 ---------- */

    /// 某个联系人的时效（分钟）；0 = 关闭
    pub fn ttl_minutes(&self, peer_id: &str) -> u64 {
        self.ttls
            .get_untracked()
            .get(peer_id)
            .copied()
            .unwrap_or(0)
    }

    /// 设置时效：落盘 + 更新界面；选了时效立即结算一次（已看过的到点就删）
    pub fn set_ttl(&self, peer_id: &str, minutes: u64) {
        if peer_id.is_empty() {
            return;
        }

        if let Some(db) = self.main_db.as_ref() {
            if let Err(err) = db.set_ttl(peer_id, minutes) {
                log::warn!("阅后即焚时效落盘失败：{err}");
            }
        }

        let mut map = self.ttls.get_untracked();
        map.insert(peer_id.to_owned(), minutes);
        self.ttls.set(map);

        if minutes > 0 {
            self.sweep_burn();
        }
    }

    /// 标记某联系人的消息「已被查看」：阅后即焚的计时起点
    fn mark_viewed(&self, device_id: &str) {
        let now = epoch_ms(std::time::Instant::now());
        let mut ids = Vec::new();

        {
            let mut history = self.history.borrow_mut();

            if let Some(lines) = history.get_mut(device_id) {
                for line in lines.iter_mut() {
                    if line.viewed_at == 0 {
                        line.viewed_at = now;
                        ids.push(line.id as i64);
                    }
                }
            }
        }

        if !ids.is_empty() {
            if let Some(db) = self.chats_db.as_ref() {
                db.set_viewed(&ids, now);
            }
        }
    }

    /// 到点的销毁：把所有「已查看且超过时效」的消息从内存和库里删掉
    pub fn sweep_burn(&self) {
        let ttls = self.ttls.get_untracked();

        if ttls.is_empty() {
            return;
        }

        let now = epoch_ms(std::time::Instant::now());
        let mut removed: Vec<i64> = Vec::new();
        let mut changed: Vec<String> = Vec::new();

        {
            let mut history = self.history.borrow_mut();

            for (peer, lines) in history.iter_mut() {
                let Some(&ttl) = ttls.get(peer) else {
                    continue;
                };

                if ttl == 0 {
                    continue;
                }

                let cutoff = (ttl as i64).saturating_mul(60_000);
                let mut kept = Vec::with_capacity(lines.len());
                let before = removed.len();

                for line in lines.drain(..) {
                    if line.viewed_at > 0 && now >= line.viewed_at.saturating_add(cutoff) {
                        removed.push(line.id as i64);
                    } else {
                        kept.push(line);
                    }
                }

                // 这个联系人发生过删除才值得刷新界面
                if removed.len() != before {
                    changed.push(peer.clone());
                }

                *lines = kept;
            }
        }

        if !removed.is_empty() {
            if let Some(db) = self.chats_db.as_ref() {
                db.delete(&removed);
            }
        }

        if let Some(id) = self.active.get_untracked() {
            if changed.iter().any(|peer| *peer == id) {
                self.show_lines(&id);
            }
        }
    }

    /// 500ms 定时器入口：会话开着且面板可见 → 新消息也算「看过」；然后扫一遍销毁
    pub fn burn_tick(&self) {
        let Some(id) = self.active.get_untracked() else {
            return;
        };

        let visible = self
            .panel
            .borrow()
            .as_ref()
            .and_then(|panel| panel.state().map(|state| state.visible))
            .unwrap_or(false);

        if visible {
            self.mark_viewed(&id);
        }

        self.sweep_burn();
    }

    /* ---------- 连接网段 ---------- */

    /// 本机网段：只读必选，广播+组播已覆盖，不进扫描名单
    pub fn own_subnets(&self) -> Vec<String> {
        raven_core::netscan::own_segments()
    }

    /// 已勾选的其他网段
    pub fn selected_subnets(&self) -> Vec<String> {
        self.settings.borrow().subnets.clone()
    }

    /// 探测候选网段（路由表 + 网关探测），结果经 500ms 轮询回填
    pub fn probe_subnets(&self) {
        if self.subnets_probing.get_untracked() {
            return;
        }

        self.subnets_probing.set(true);

        let (tx, rx) = std::sync::mpsc::channel();
        *self.subnet_rx.borrow_mut() = Some(rx);

        let discovery = self.discovery.clone();

        std::thread::Builder::new()
            .name("raven-probe".into())
            .spawn(move || {
                let own = raven_core::netscan::own_segments();
                let peer_ips = || {
                    discovery
                        .as_ref()
                        .map(|d| d.peer_ips())
                        .unwrap_or_default()
                };
                let packet = || discovery.as_ref().and_then(|d| d.announce_packet());

                let _ = tx.send(raven_core::netscan::probe_segments(&own, &peer_ips, &packet));
            })
            .ok();
    }

    /// 500ms 定时器里收探测结果
    pub fn poll_subnets(&self) {
        let Some(rx) = self.subnet_rx.borrow_mut().take() else {
            return;
        };

        match rx.try_recv() {
            Ok(list) => {
                self.subnet_candidates.set(list);
                self.subnets_probing.set(false);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                // 探测还没完，通道放回去下一轮再收
                *self.subnet_rx.borrow_mut() = Some(rx);
            }
            Err(_) => {
                // 线程挂了也别卡住界面
                self.subnets_probing.set(false);
            }
        }
    }

    /// 勾选/取消一个网段：落盘 + 扫描线程立即生效
    pub fn toggle_subnet(&self, segment: &str) {
        if raven_core::netscan::parse_subnet(segment).is_none() {
            return;
        }

        let mut subnets = self.settings.borrow().subnets.clone();

        if let Some(pos) = subnets.iter().position(|net| net == segment) {
            subnets.remove(pos);
        } else {
            subnets.push(segment.to_owned());
        }

        self.settings.borrow_mut().subnets = subnets.clone();
        self.dirty.set(true);

        if let Some(discovery) = self.discovery.as_ref() {
            discovery.set_extra_subnets(subnets);
        }
    }

    /// 会话滚动容器的锚点：新消息进来时滚到底
    pub fn register_chat_scroll(&self, element: nsh_core::element::ElementRef) {
        self.chat_scroll.replace(Some(element));
    }

    /// 行数变了才滚到底：回看历史时不被状态刷新打断
    pub fn sync_chat_scroll(&self, count: usize) {
        if self.chat_len.get() == count {
            return;
        }

        self.chat_len.set(count);

        if let Some(scroll) = self.chat_scroll.borrow().as_ref() {
            scroll.scroll_to_end(false);
        }
    }

    /// 列表重建前清掉旧锚点
    pub fn clear_line_refs(&self) {
        self.line_refs.borrow_mut().clear();
    }

    /// 点引用块：滚回原消息
    pub fn reveal_line(&self, id: u64) {
        let reference = self.line_refs.borrow().get(&id).cloned();

        if let Some(reference) = reference {
            reference.reveal(
                nsh_core::RevealOptions::default()
                    .vertical(nsh_core::ScrollAlignment::Center),
            );
        }
    }

    /// 造一条出站消息：领编号、初始状态「发送中」；`file` 非空即文件消息
    fn outgoing_line(&self, text: String, file: Option<(String, std::path::PathBuf)>) -> ChatLine {
        let id = self.next_line_id();
        let mid = format!("{}-{id}", self.settings.borrow().device_id);

        ChatLine {
            outgoing: true,
            text,
            at: std::time::Instant::now(),
            id,
            status: LineStatus::Sending,
            mid,
            file,
            img: None,
            reply: None,
            viewed_at: 0,
            recalled: false,
        }
    }

    /// 发送：粘贴块里的图片逐条先发，文字消息最后发
    pub fn send_draft(&self) {
        let text = self.draft.borrow().trim().to_owned();
        let images = self.pending_images.get_untracked();

        if text.is_empty() && images.is_empty() {
            return;
        }

        if let Some(peer) = self.active_peer() {
            // 引用回复挂在第一条上：先图后字，第一条就是粘贴块的第一张
            let reply = self.reply.get_untracked();

            for image in &images {
                let mut line = self.outgoing_line(String::new(), None);
                line.img = Some(image.path.clone());
                line.reply = reply.clone();
                let mid = line.mid.clone();
                let line_id = line.id;
                self.push_line(&peer.id, line);
                self.record_chat(&peer.id, &peer.name, peer.platform.key());
                self.transfer_to(&peer, "", Some(image.path.clone()), line_id, &mid);
            }

            if !text.is_empty() {
                let mut line = self.outgoing_line(text.clone(), None);
                line.reply = reply.filter(|_| images.is_empty());
                let mid = line.mid.clone();
                let line_id = line.id;
                self.push_line(&peer.id, line);
                self.record_chat(&peer.id, &peer.name, peer.platform.key());
                self.transfer_to(&peer, &text, None, line_id, &mid);
            }
        }

        self.reply.set(None);

        if !images.is_empty() {
            self.pending_images.set(Vec::new());
        }

        // 发完清掉这个会话的草稿存档
        if let Some(current) = self.active.get_untracked() {
            self.drafts.borrow_mut().remove(&current);
            self.pendings.borrow_mut().remove(&current);
        }

        self.reset_draft();
    }

    /// 清空输入框
    fn reset_draft(&self) {
        self.draft.replace(String::new());
        self.rebuild_key.set(self.rebuild_key.get() + 1);
        self.clear_tick
            .set(self.clear_tick.get_untracked().wrapping_add(1));
    }

    /// 选一个文件发过去
    pub fn send_file(&self) {
        let Some(peer) = self.active_peer() else {
            log::info!("点上传：当前会话没有对应设备，忽略");
            return;
        };

        // 对话框交给 NSH：三端都用系统原生选择框，且是**异步回调**，不占线程。
        // 自己弹 `NSOpenPanel runModal` 有两处坑：它把 AppKit 主线程整个卡在模态
        // 循环里（桌宠与面板都不再重绘），而聊天窗口是 `WindowLevel::Floating`
        // （app.rs:254），普通层级的模态面板被压在它下面——看起来就是「点了没反应」。
        let state = crate::state::state();
        let lang = state.lang.get_untracked();
        state.file_picking.set(true);
        nsh_core::element::spawn(async move {
            let picked =
                nsh_core::element::pick_paths(nsh_core::file_dialog::OpenDialog::files()).await;
            state.file_picking.set(false);

            match picked {
                Ok(Some(paths)) => {
                    log::info!("选择了 {} 个文件", paths.len());

                    for path in paths {
                        state.send_picked_file(&peer, path);
                    }
                }
                Ok(None) => log::info!("文件选择框被取消"),
                Err(err) => {
                    log::warn!("文件选择框没弹出来：{err}");
                    state.set_notice(raven_core::i18n::tr(lang).notice_picker_failed);
                }
            }
        });
    }

    fn send_picked_file(&self, peer: &Device, path: std::path::PathBuf) {
        // 图片文件走图片消息（≤3MB），超限只提示不发送
        if raven_core::settings::is_image_path(&path) {
            let too_big = std::fs::metadata(&path)
                .map(|meta| meta.len() > IMAGE_MAX_BYTES)
                .unwrap_or(false);

            if too_big {
                self.set_notice(raven_core::i18n::tr(self.lang.get()).notice_image_too_big);
                return;
            }

            self.send_image_to(peer, path);
            return;
        }

        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| raven_core::i18n::tr(self.lang.get()).fallback_file.to_owned());

        let line = self.outgoing_line(name.clone(), Some((name, path.clone())));
        let mid = line.mid.clone();
        let line_id = line.id;
        self.push_line(&peer.id, line);
        self.record_chat(&peer.id, &peer.name, peer.platform.key());
        self.transfer_to(peer, "", Some(path), line_id, &mid);
    }

    /// 把文件拖进会话窗口松手：立即发给当前会话的联系人。
    /// `uris` 是系统拖放给的 `file:` URL（含百分号转义），逐个还原路径后
    /// 走与「选择文件」相同的发送流程（图片 ≤3MB 按图片消息发）。
    pub fn drop_files_on_chat(&self, uris: Vec<String>) {
        let Some(peer) = self.active_peer() else {
            return;
        };

        for uri in uris {
            let Some(path) = nsh_core::access::file_url_path(&uri) else {
                continue;
            };

            // 拖进来的是文件夹就跳过，免得发一份读不出来的文件
            if !path.is_file() {
                continue;
            }

            self.send_picked_file(&peer, path);
        }
    }

    /* ---------- 图片消息 ---------- */

    /// 图片消息的缓存目录：received 相邻的 cache/imgs
    fn image_cache_dir(&self) -> std::path::PathBuf {
        raven_core::settings::image_cache_dir(&self.settings.borrow().download_dir)
    }

    /// 临时文件目录：received 相邻的 cache/tmp，截图中间产物放这里
    #[cfg(any(target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
    pub fn temp_cache_dir(&self) -> std::path::PathBuf {
        let dir = raven_core::settings::temp_cache_dir(&self.settings.borrow().download_dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// 把收到的图片文件挪进 cache/imgs；挪不动就留在原地（原路径返回）
    fn take_image_into_cache(&self, path: std::path::PathBuf) -> Option<std::path::PathBuf> {
        let dir = self.image_cache_dir();

        if !std::fs::create_dir_all(&dir).is_ok() {
            return Some(path);
        }

        let name = path
            .file_name()
            .map(|name| name.to_os_string())
            .unwrap_or_default();
        let mut target = dir.join(&name);
        let mut seq = 1;

        while target.exists() {
            let stem = path.file_stem().unwrap_or_default().to_os_string();
            let ext = path.extension().map(|value| value.to_os_string());
            let mut renamed = stem;
            renamed.push(format!(" ({seq})"));

            if let Some(ext) = &ext {
                renamed.push(".");
                renamed.push(ext);
            }

            target = dir.join(renamed);
            seq += 1;
        }

        match std::fs::rename(&path, &target) {
            Ok(()) => Some(target),
            // 同盘被占用/跨盘时退化为复制；再不行原样收下
            Err(_) => {
                if std::fs::copy(&path, &target).is_ok() {
                    let _ = std::fs::remove_file(&path);
                    Some(target)
                } else {
                    Some(path)
                }
            }
        }
    }

    /// 解码缩略图（最长边 320），同一文件只解一次
    pub fn thumb_of(&self, path: &std::path::Path) -> Option<Rc<Thumb>> {
        if let Some(thumb) = self.thumbs.borrow().get(path) {
            return Some(thumb.clone());
        }

        let thumb = decode_thumb(path, 320)?;

        self.thumbs
            .borrow_mut()
            .insert(path.to_path_buf(), Rc::new(thumb.clone()));

        Some(Rc::new(thumb))
    }

    /// 预览用的大图（最长边 2048），同一文件只解一次
    pub fn preview_of(&self, path: &std::path::Path) -> Option<Rc<Thumb>> {
        if let Some(full) = self.previews.borrow().get(path) {
            return Some(full.clone());
        }

        let full = decode_thumb(path, 2048)?;

        self.previews
            .borrow_mut()
            .insert(path.to_path_buf(), Rc::new(full.clone()));

        Some(Rc::new(full))
    }

    /// 粘贴进待发区：截图/复制的位图走 `files`，资源管理器里复制的
    /// 图片文件路径走 `uris`；超 3MB 或超过 10 张给提示
    pub fn add_pasted_images(
        &self,
        files: Vec<nsh_core::PastedFile>,
        uris: Vec<String>,
    ) {
        let mut pending = self.pending_images.get_untracked();

        for file in files {
            if !file.mime.starts_with("image/") {
                continue;
            }

            if file.data.is_empty() {
                continue;
            }

            if pending.len() >= IMAGE_MAX_COUNT {
                self.set_notice(raven_core::i18n::tr(self.lang.get()).notice_image_limit);
                return;
            }

            if file.data.len() as u64 > IMAGE_MAX_BYTES {
                self.set_notice(raven_core::i18n::tr(self.lang.get()).notice_image_too_big);
                continue;
            }

            let Some(pending_img) = self.stage_pasted_image(&file.data, &file.name) else {
                continue;
            };

            pending.push(pending_img);
        }

        for uri in uris {
            if pending.len() >= IMAGE_MAX_COUNT {
                self.set_notice(raven_core::i18n::tr(self.lang.get()).notice_image_limit);
                return;
            }

            let path = std::path::PathBuf::from(
                uri.trim_start_matches("file:///")
                    .trim_start_matches("file://"),
            );

            if !raven_core::settings::is_image_path(&path) {
                continue;
            }

            let too_big = std::fs::metadata(&path)
                .map(|meta| meta.len() > IMAGE_MAX_BYTES)
                .unwrap_or(true);

            if too_big {
                self.set_notice(raven_core::i18n::tr(self.lang.get()).notice_image_too_big);
                continue;
            }

            let Some(thumb) = decode_thumb(&path, 320) else {
                continue;
            };

            pending.push(PendingImage {
                path,
                thumb: Rc::new(thumb),
            });
        }

        self.pending_images.set(pending);
    }

    /// 待发图片字节落盘 cache/imgs，做缩略图
    fn stage_pasted_image(&self, data: &[u8], name: &str) -> Option<PendingImage> {
        let dir = self.image_cache_dir();
        let _ = std::fs::create_dir_all(&dir);

        // 剪贴板里的图常没有名字；按扩展名兜底成 image-<毫秒>.png
        let ext = raven_core::settings::is_image_ext(name)
            .then(|| name.rsplit_once('.').unwrap().1.to_lowercase())
            .unwrap_or_else(|| "png".to_owned());
        let mut path;
        let mut seq = 0;

        loop {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|span| span.as_millis())
                .unwrap_or(0);
            let suffix = if seq == 0 {
                String::new()
            } else {
                format!("-{seq}")
            };
            path = dir.join(format!("paste-{stamp}{suffix}.{ext}"));

            if !path.exists() {
                break;
            }

            seq += 1;
        }

        std::fs::write(&path, data).ok()?;
        let thumb = decode_thumb(&path, 320)?;

        Some(PendingImage {
            path,
            thumb: Rc::new(thumb),
        })
    }

    /// 移掉粘贴块里的一张待发图（顺带删掉暂存文件）
    pub fn remove_pending_image(&self, index: usize) {
        let mut pending = self.pending_images.get_untracked();

        if index < pending.len() {
            let removed = pending.remove(index);
            let _ = std::fs::remove_file(&removed.path);
        }

        self.pending_images.set(pending);
    }

    /// 开始一次系统截图：已在截图就忽略重复点击
    pub fn begin_screenshot(&self) -> bool {
        !self.screenshot_busy.replace(true)
    }

    /// 截图结束（成功、取消或失败）：恢复焦点判断，允许下一次截图
    pub fn end_screenshot(&self) {
        self.screenshot_busy.set(false);
        self.file_picking.set(false);
    }

    /// 面板刚显示：记下时刻与当时的前台 App，作为失焦判断的基线
    pub fn mark_shown(&self) {
        self.shown_at.set(Some(std::time::Instant::now()));
        #[cfg(target_os = "macos")]
        {
            *self.frontmost_at_show.borrow_mut() = crate::platform::foreground_app_id();
        }
    }

    /// 前台 App 相对面板显示时是否已经换成「别的」App（macOS 菜单栏 App 的失焦信号）。
    /// 基线在 focus 之前记录：如果面板让本 App 短暂成了前台，不算切走，否则会误收。
    #[cfg(target_os = "macos")]
    pub fn frontmost_changed(&self) -> bool {
        let Some(base) = self.frontmost_at_show.borrow().clone() else {
            return false;
        };
        let Some(now) = crate::platform::foreground_app_id() else {
            return false;
        };
        now != base && crate::platform::foreground_is_other_process()
    }

    /// 聊天页输入区上方的一次性提示，2.6 秒后自动消失
    pub fn set_notice(&self, message: &'static str) {
        self.notice.set(Some(message.to_owned()));

        let state = crate::state::state();
        nsh_core::element::set_timeout(std::time::Duration::from_millis(2600), move || {
            state.notice.set(None);
        });
    }

    /// 发送一张图片消息（路径必须已落盘）
    fn send_image_to(&self, peer: &Device, path: std::path::PathBuf) {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| raven_core::i18n::tr(self.lang.get()).fallback_image.to_owned());

        let mut line = self.outgoing_line(name, None);
        line.img = Some(path.clone());
        let mid = line.mid.clone();
        let line_id = line.id;
        self.push_line(&peer.id, line);
        self.record_chat(&peer.id, &peer.name, peer.platform.key());
        self.transfer_to(peer, "", Some(path), line_id, &mid);
    }

    /* ---------- 文件操作入口 ---------- */

    /// 右键「打开」：系统默认程序打开文件
    pub fn open_line_file(&self, path: &std::path::Path) {
        if path.exists() {
            crate::shell::open_path(path);
        }
    }

    /// 右键「在文件夹中显示」：资源管理器 / Finder 选中该文件
    pub fn reveal_line_file(&self, path: &std::path::Path) {
        if path.exists() {
            crate::shell::reveal_path(path);
        }
    }

    /// 点缩略图：打开内置图片预览（独立浮层，不受主窗口大小限制）
    pub fn open_image_view(&self, path: &std::path::Path) {
        self.image_view.set(Some(path.to_path_buf()));
    }

    pub fn close_image_view(&self) {
        self.image_view.set(None);
    }

    /// 预览窗的上一张/下一张：在当前会话的图片消息间循环切换
    pub fn image_view_step(&self, forward: bool) {
        let Some(current) = self.image_view.get_untracked() else {
            return;
        };

        let Some(active) = self.active.get_untracked() else {
            return;
        };

        // 会话里出现过的图片按消息顺序去重排队
        let lines = self
            .history
            .borrow()
            .get(&active)
            .cloned()
            .unwrap_or_default();
        let mut paths: Vec<std::path::PathBuf> = Vec::new();

        for line in &lines {
            if let Some(path) = &line.img {
                if !paths.contains(path) {
                    paths.push(path.clone());
                }
            }
        }

        if paths.len() < 2 {
            return;
        }

        let next = match paths.iter().position(|path| *path == current) {
            Some(index) => {
                let step = if forward { 1 } else { paths.len() - 1 };
                (index + step) % paths.len()
            }
            None => 0,
        };

        self.image_view.set(Some(paths[next].clone()));
    }

    /// 图片预览窗口句柄（app.rs 的 500ms 泵用来开/关窗口）
    pub fn img_window(&self) -> &RefCell<Option<WindowRef>> {
        &self.img_window
    }

    /// 手动补发一条失败的出站消息：行状态回「发送中」，同 id 重发
    pub fn retry_line(&self, line_id: u64) {
        let found = {
            let history = self.history.borrow();

            history.iter().find_map(|(id, lines)| {
                lines
                    .iter()
                    .find(|line| line.id == line_id && line.outgoing)
                    .map(|line| (id.clone(), line.clone()))
            })
        };

        let Some((device_id, line)) = found else {
            return;
        };
        let Some(peer) = self.peer_by_id(&device_id) else {
            return;
        };

        {
            let mut history = self.history.borrow_mut();

            if let Some(lines) = history.get_mut(&device_id) {
                if let Some(target) = lines.iter_mut().find(|l| l.id == line_id) {
                    target.status = LineStatus::Sending;
                }
            }
        }

        if let Some(db) = self.chats_db.as_ref() {
            db.update_status(line_id as i64, status_code(LineStatus::Sending));
        }

        if self.active.get_untracked().as_deref() == Some(device_id.as_str()) {
            self.show_lines(&device_id);
        }

        // 图片消息与文件消息一样靠落盘路径补发
        let file = match (&line.file, &line.img) {
            (Some((_, path)), _) if path.exists() => Some(path.clone()),
            (None, Some(path)) if path.exists() => Some(path.clone()),
            _ => None,
        };

        if (line.file.is_some() || line.img.is_some()) && file.is_none() {
            // 原文件已不在，没法补发
            if let Ok(mut map) = self.send_results.lock() {
                map.insert(line_id, LineStatus::Failed);
            }

            return;
        }

        self.transfer_to(&peer, &line.text, file, line_id, &line.mid);
    }

    fn transfer_to(
        &self,
        peer: &Device,
        text: &str,
        file: Option<std::path::PathBuf>,
        line_id: u64,
        mid: &str,
    ) {
        let port = if peer.port == 0 {
            raven_core::transfer::PORT
        } else {
            peer.port
        };
        let ip = peer.ip.clone();
        let web = peer.platform.is_web();
        let web_id = peer.id.clone();
        let peer_pk = peer.pk.clone();
        let from = self.name.get_untracked();
        let from_id = self.settings.borrow().device_id.clone();
        let text = text.to_owned();
        let mid = mid.to_owned();

        // 端到端加密在主线程算好（thread 里不能借 self）：
        // 桌面对桌面且对方有公钥 → 封 LSE1: 密文；网页设备/老版本保持明文
        let payload = {
            let sk = self.settings.borrow().crypto_sk.clone();

            if file.is_none() && !web && !peer_pk.is_empty() && !sk.is_empty() {
                raven_core::crypto::shared_key(&sk, &peer_pk)
                    .and_then(|key| raven_core::crypto::seal(&key, &text))
                    .unwrap_or_else(|| text.clone())
            } else {
                text.clone()
            }
        };

        let results = self.send_results.clone();
        let pending = self.pending_acks.clone();

        log::info!("后台发送线程启动：file={} text={}", file.is_some(), !text.is_empty());

        std::thread::spawn(move || {
            let done = |status: LineStatus| {
                if let Ok(mut map) = results.lock() {
                    map.insert(line_id, status);
                }
            };

            match file {
                // 网页设备：图片走宿主中转（/api/image 存图 + 暂存箱下发）；
                // 普通文件没有落盘通道，仍然判失败
                Some(path) if web => {
                    if !raven_core::settings::is_image_path(&path) {
                        log::info!("{web_id} 是网页设备，收不了普通文件");
                        done(LineStatus::Failed);
                        return;
                    }

                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| "image.png".to_owned());

                    match raven_core::transfer::send_image_web(
                        &ip, port, &web_id, &mid, &from, &name, &path,
                    ) {
                        Ok(seq) => {
                            if let Ok(mut map) = pending.lock() {
                                map.insert(
                                    line_id,
                                    PendingAck {
                                        ip,
                                        port,
                                        web_id,
                                        seq,
                                        mid,
                                        from,
                                        text: String::new(),
                                        image: Some(path),
                                        attempts: 0,
                                        since: std::time::Instant::now(),
                                    },
                                );
                            }
                        }
                        Err(err) => {
                            log::warn!("发给 {web_id} 图片失败：{err}");
                            done(LineStatus::Failed);
                        }
                    }
                }
                Some(path) => {
                    let status =
                        match raven_core::transfer::send_file(&ip, port, &from, &from_id, &mid, &path)
                        {
                        Ok(raven_core::transfer::FileResult::Delivered) => LineStatus::Sent,
                        Ok(raven_core::transfer::FileResult::Declined) => {
                            log::info!("{ip}:{port} 拒收了文件");
                            LineStatus::Rejected
                        }
                        Ok(raven_core::transfer::FileResult::Timeout) => {
                            log::warn!("{ip}:{port} 一直没点接收，放弃");
                            LineStatus::Failed
                        }
                        Err(err) => {
                            log::warn!("发给 {ip}:{port} 失败：{err}");
                            LineStatus::Failed
                        }
                    };
                    done(status);
                }
                None => {
                    if web {
                        // 进了宿主的暂存箱还不算送达，交给 ack 线程盯 acked 游标
                        match raven_core::transfer::send_text_web(
                            &ip, port, &web_id, &mid, &from, &text,
                        ) {
                            Ok(seq) => {
                                if let Ok(mut map) = pending.lock() {
                                    map.insert(
                                        line_id,
                                        PendingAck {
                                            ip,
                                            port,
                                            web_id,
                                            seq,
                                            mid,
                                            from,
                                            text,
                                            image: None,
                                            attempts: 0,
                                            since: std::time::Instant::now(),
                                        },
                                    );
                                }
                            }
                            Err(err) => {
                                log::warn!("发给 {web_id} 失败：{err}");
                                done(LineStatus::Failed);
                            }
                        }

                        return;
                    }

                    let status = {
                        match raven_core::transfer::send_text(&ip, port, &from, &from_id, &mid, &payload)
                        {
                            Ok(()) => LineStatus::Sent,
                            Err(err) => {
                                log::warn!("发给 {ip}:{port} 失败：{err}");
                                LineStatus::Failed
                            }
                        }
                    };
                    done(status);
                }
            }
        });
    }

    /// 把后台发送结果并回会话记录（界面 500ms 轮询一次）
    pub fn sync_send_results(&self) {
        let drained: Vec<(u64, LineStatus)> = {
            let Ok(mut map) = self.send_results.lock() else {
                return;
            };

            if map.is_empty() {
                return;
            }

            map.drain().collect()
        };

        {
            let mut history = self.history.borrow_mut();

            for lines in history.values_mut() {
                for line in lines.iter_mut() {
                    if let Some(&(_, status)) = drained.iter().find(|(id, _)| *id == line.id) {
                        line.status = status;

                        if let Some(db) = self.chats_db.as_ref() {
                            db.update_status(line.id as i64, status_code(status));
                        }
                    }
                }
            }
        }

        // 会话正开着：重推 lines 触发重绘
        if let Some(id) = self.active.get_untracked() {
            self.show_lines(&id);
        }
    }

    fn show_lines(&self, device_id: &str) {
        let lines = self
            .history
            .borrow()
            .get(device_id)
            .cloned()
            .unwrap_or_default();

        self.lines.set(lines);
    }

    fn push_line(&self, device_id: &str, line: ChatLine) {
        self.persist_line(device_id, &line);

        let mut history = self.history.borrow_mut();
        let lines = history.entry(device_id.to_owned()).or_default();

        lines.push(line);

        if lines.len() > 200 {
            lines.remove(0);
        }

        let snapshot = lines.clone();

        drop(history);

        if self.active.get_untracked().as_deref() == Some(device_id) {
            self.lines.set(snapshot);
        }

        // 会话列表（按联系人聚合）也跟着刷新
        self.conv_tick.set(self.conv_tick.get_untracked().wrapping_add(1));
    }

    /// 在本地记录里按行号找一行（连同所属联系人）
    fn find_line(&self, line_id: u64) -> Option<(String, ChatLine)> {
        let history = self.history.borrow();

        history.iter().find_map(|(device_id, lines)| {
            lines
                .iter()
                .find(|line| line.id == line_id)
                .map(|line| (device_id.clone(), line.clone()))
        })
    }

    /// 收到对方的撤回通知：把那条消息清空，只留一行「撤回了一条消息」
    ///
    /// 撤回请求在协议里只带消息编号，所以接收端得自己把关：
    /// 编号必须是这个联系人自己发的（`mid` = `{发送方设备号}-{行号}`），
    /// 且消息还在 3 分钟撤回时限内，避免伪造一条撤回通知把整段聊天记录清掉。
    fn apply_recall(&self, device_id: &str, mid: &str) {
        if mid.is_empty() || device_id.is_empty() {
            return;
        }

        if !mid.starts_with(&format!("{device_id}-")) {
            log::warn!("撤回通知与发送方不匹配，忽略：{mid}");
            return;
        }

        let target = {
            let mut history = self.history.borrow_mut();

            history.get_mut(device_id).and_then(|lines| {
                lines
                    .iter_mut()
                    .find(|line| {
                        !line.outgoing
                            && !line.recalled
                            && line.mid == mid
                            // 接收端也守时限：太旧的消息一律不认撤回
                            && line.at.elapsed() <= RECALL_WINDOW
                    })
                    .map(|line| {
                        // 撤回后本机不该还留着原文
                        line.recalled = true;
                        line.text.clear();
                        line.file = None;
                        line.img = None;
                        line.clone()
                    })
            })
        };

        let Some(line) = target else {
            return;
        };

        self.persist_line(device_id, &line);

        if self.active.get_untracked().as_deref() == Some(device_id) {
            self.show_lines(device_id);
        }

        self.conv_tick
            .set(self.conv_tick.get_untracked().wrapping_add(1));
    }

    /// 撤回：本机换成灰色提示，同时通知对方一起删（3 分钟内才允许）
    pub fn recall_line(&self, line_id: u64) {
        let Some((device_id, line)) = self.find_line(line_id) else {
            return;
        };

        if !line.outgoing || line.recalled || line.at.elapsed() > RECALL_WINDOW {
            return;
        }

        self.close_url_qr_for(line_id);

        {
            let mut history = self.history.borrow_mut();

            if let Some(lines) = history.get_mut(&device_id) {
                if let Some(target) = lines.iter_mut().find(|line| line.id == line_id) {
                    target.recalled = true;
                }
            }
        }

        let recalled = self
            .history
            .borrow()
            .get(&device_id)
            .and_then(|lines| lines.iter().find(|line| line.id == line_id).cloned());

        let Some(recalled) = recalled else {
            return;
        };

        self.persist_line(&device_id, &recalled);

        if self.active.get_untracked().as_deref() == Some(device_id.as_str()) {
            self.show_lines(&device_id);
        }

        self.conv_tick
            .set(self.conv_tick.get_untracked().wrapping_add(1));

        // 网页设备收不到撤回通知，只能本机撤回
        if recalled.mid.is_empty() {
            return;
        }

        let Some(peer) = self.peer_by_id(&device_id) else {
            return;
        };

        if peer.platform.is_web() || peer.ip.is_empty() {
            return;
        }

        let port = if peer.port == 0 {
            raven_core::transfer::PORT
        } else {
            peer.port
        };
        let ip = peer.ip.clone();
        let from = self.name.get_untracked();
        let from_id = self.settings.borrow().device_id.clone();
        let mid = recalled.mid.clone();

        std::thread::spawn(move || {
            if let Err(err) = raven_core::transfer::send_recall(&ip, port, &from, &from_id, &mid) {
                log::warn!("撤回通知发送失败：{err}");
            }
        });
    }

    /// 删除：只从本机记录里删掉这一行，对方不受影响
    pub fn delete_line(&self, line_id: u64) {
        let Some((device_id, _)) = self.find_line(line_id) else {
            return;
        };

        self.close_url_qr_for(line_id);

        {
            let mut history = self.history.borrow_mut();

            if let Some(lines) = history.get_mut(&device_id) {
                lines.retain(|line| line.id != line_id);
            }
        }

        if let Some(db) = self.chats_db.as_ref() {
            db.delete(&[line_id as i64]);
        }

        self.line_refs.borrow_mut().remove(&line_id);

        if self.active.get_untracked().as_deref() == Some(device_id.as_str()) {
            self.show_lines(&device_id);
        }

        self.conv_tick
            .set(self.conv_tick.get_untracked().wrapping_add(1));
    }

    /// 「重新编辑」：把撤回的文本回填到输入框，方便直接再发一次
    pub fn reedit_line(&self, line_id: u64) {
        let Some((_, line)) = self.find_line(line_id) else {
            return;
        };

        if line.text.is_empty() {
            return;
        }

        self.draft.replace(line.text);
        self.rebuild_key.set(self.rebuild_key.get() + 1);
        self.clear_tick
            .set(self.clear_tick.get_untracked().wrapping_add(1));
    }

    /// 领一个行号：重启后从库里最大 id 继续
    fn next_line_id(&self) -> u64 {
        let id = self.line_seq.get();
        self.line_seq.set(id + 1);
        id
    }

    /// 落库；失败只记日志，不影响界面
    fn persist_line(&self, device_id: &str, line: &ChatLine) {
        let Some(db) = self.chats_db.as_ref() else {
            return;
        };

        let stored = StoredMessage {
            id: line.id as i64,
            peer_id: device_id.to_owned(),
            outgoing: line.outgoing,
            text: line.text.clone(),
            at_ms: epoch_ms(line.at),
            status: status_code(line.status),
            mid: line.mid.clone(),
            file_name: line.file.as_ref().map(|(name, _)| name.clone()),
            file_path: line
                .file
                .as_ref()
                .map(|(_, path)| path.to_string_lossy().to_string()),
            img_path: line
                .img
                .as_ref()
                .map(|path| path.to_string_lossy().to_string()),
            reply_id: line.reply.as_ref().map(|reply| reply.id as i64),
            reply_text: line.reply.as_ref().map(|reply| reply.text.clone()),
            viewed_at: line.viewed_at,
            recalled: line.recalled,
        };

        if let Err(err) = db.insert(&stored) {
            log::warn!("聊天记录落库失败：{err}");
        }
    }

    /// 切语言：写进设置，下次启动还用这个
    pub fn set_lang(&self, lang: Lang) {
        self.lang.set(lang);
        self.settings.borrow_mut().lang_override = Some(lang.code().to_owned());
        self.dirty.set(true);
    }

    /// 面板打开时把未读清零；闪烁也跟着停
    pub fn mark_inbox_seen(&self) {
        // 与 refresh_inbox 的口径一致：撤回通知不算未读
        let messages = self
            .received
            .get_untracked()
            .iter()
            .filter(|item| item.kind != raven_core::transfer::Kind::Recall)
            .count();

        self.seen.set(messages);
        self.unread.set(0);
        self.flash.set(false);
    }

    /// 宠物环形正处于文件拖拽模式
    pub fn is_dragging(&self) -> bool {
        self.drag_files.borrow().is_some()
    }

    /// 拖拽环形的联系人列表（下标与头像一一对应）
    pub fn drag_ring(&self) -> Vec<Device> {
        self.drag_peers.borrow().clone()
    }

    /// 「在线设备 + 最近聊过的联系人」组合，最多 `RING_MAX`（7）个。
    /// 单击宠物展开的环形与拖文件时的环形共用这一份列表，
    /// 让用户点开就是最近可能要联系的人，而不是只显示当前广播到的设备。
    /// 最终按最近联系时间倒序（越近越靠前，没聊过的排最后），环形按顺序由上往下排。
    pub fn ring_devices(&self) -> Vec<Device> {
        let mut devices: Vec<Device> = self
            .peers
            .get_untracked()
            .into_iter()
            .filter(|device| device.online)
            .collect();
        let chats = self.chat_contacts.get_untracked();
        let mut recent = chats.clone();
        recent.sort_by_key(|chat| std::cmp::Reverse(chat.chat_at));

        // 在线不够时补最近聊过的（离线也要能选，发送方不拦）
        for chat in &recent {
            if devices.len() >= crate::platform::overlay::RING_MAX {
                break;
            }

            if devices.iter().any(|device| device.id == chat.peer_id) {
                continue;
            }

            let name = if chat.name.is_empty() {
                chat.peer_id.clone()
            } else {
                chat.name.clone()
            };

            devices.push(Device {
                id: chat.peer_id.clone(),
                name,
                platform: Platform::from_key(&chat.platform),
                ip: String::new(),
                port: 0,
                pk: String::new(),
                avatar: chat.avatar,
                trusted: false,
                online: false,
                seen_secs: 0,
            });
        }

        devices.truncate(crate::platform::overlay::RING_MAX);
        sort_ring_devices(&mut devices, &self.history.borrow(), &chats);
        devices
    }

    /// 文件拖入宠物窗口：暂存路径，展开「在线 + 最近联系」环形
    pub fn begin_file_drag(&self, paths: Vec<std::path::PathBuf>) {
        self.drag_peers.replace(self.ring_devices());
        self.drag_files.replace(Some(paths));
        self.ring.set(true);
    }

    /// 拖拽离开了宠物窗口：收起环形
    pub fn end_file_drag(&self) {
        if self.drag_files.borrow_mut().take().is_some() {
            self.ring.set(false);
        }
    }

    /// 松手：落在某个头像上就直接把文件发过去（发送方免确认，接收方仍弹确认卡片）
    /// `paths` 可注入：macOS 从 AppKit 回调里取，Windows 从 `drag_files` 暂存里取
    pub fn file_dropped_with(&self, index: Option<usize>, paths: Option<Vec<std::path::PathBuf>>) {
        log::info!(
            "松手处理：index={index:?} 有暂存文件={} 环内设备数={}",
            self.drag_files.borrow().is_some(),
            self.drag_peers.borrow().len()
        );
        let paths = paths.or_else(|| self.drag_files.borrow_mut().take());
        let peers = self.drag_peers.borrow().clone();
        self.ring.set(false);

        let (Some(paths), Some(index)) = (paths, index) else {
            return;
        };
        let Some(peer) = peers.get(index) else {
            return;
        };

        log::info!(
            "目标设备：{} ip={} port={} platform={:?} online={}",
            peer.name,
            peer.ip,
            peer.port,
            peer.platform.key(),
            peer.online
        );

        if peer.platform.is_web() {
            log::info!("{} 是网页设备，收不了文件", peer.name);
        }

        if !peer.online {
            log::info!("{} 已离线，这次发送大概率失败", peer.name);
        }

        for path in paths {
            // 拖入的图片按图片消息发（≤3MB），超限只提示
            if raven_core::settings::is_image_path(&path) {
                let too_big = std::fs::metadata(&path)
                    .map(|meta| meta.len() > IMAGE_MAX_BYTES)
                    .unwrap_or(false);

                if too_big {
                    self.set_notice(raven_core::i18n::tr(self.lang.get()).notice_image_too_big);
                    continue;
                }

                self.send_image_to(peer, path);
                continue;
            }

            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| raven_core::i18n::tr(self.lang.get()).fallback_file.to_owned());
            let line = self.outgoing_line(name.clone(), Some((name, path.clone())));
            let mid = line.mid.clone();
            let line_id = line.id;
            self.push_line(&peer.id, line);
            self.record_chat(&peer.id, &peer.name, peer.platform.key());
            self.transfer_to(peer, "", Some(path), line_id, &mid);
        }
    }

    /// 「收藏」按钮
    pub fn is_favorite(&self, peer_id: &str) -> bool {
        self.favorites
            .get()
            .iter()
            .any(|contact| contact.peer_id == peer_id)
    }

    /// 「收藏」按钮；`name` 与头像存下来，离线时也能显示
    pub fn toggle_favorite(&self, peer_id: &str, name: &str) {
        let Some(db) = self.main_db.as_ref() else {
            return;
        };

        let avatar = self
            .peers
            .get_untracked()
            .into_iter()
            .find(|peer| peer.id == peer_id)
            .map(|peer| peer.avatar)
            .or_else(|| {
                self.chat_contacts
                    .get_untracked()
                    .into_iter()
                    .find(|chat| chat.peer_id == peer_id)
                    .map(|chat| chat.avatar)
            })
            .unwrap_or(0);

        if let Err(err) = db.toggle_favorite(peer_id, name, avatar) {
            log::warn!("收藏落盘失败：{err}");
        }

        self.favorites.set(db.load_contacts());
    }

    /// 输入框逐字回调：只暂存，不 trim、不截断、不改写
    /// （边输边清洗会把空格吃掉、把拼音/候选打断）
    pub fn stage_name(&self, raw: &str) {
        *self.name_draft.borrow_mut() = Some(raw.to_string());
    }

    /// 输入框的初值：有未提交草稿用草稿，否则用已生效的昵称。
    /// 读的是 `get_untracked`，打字时不会触发重建输入框。
    pub fn name_text(&self) -> String {
        self.name_draft
            .borrow()
            .clone()
            .unwrap_or_else(|| self.name.get_untracked())
    }

    /// 提交昵称：去控制字符、trim、最多 24 字；留空回退到自动名
    pub fn commit_name(&self) {
        let Some(raw) = self.name_draft.borrow_mut().take() else {
            return;
        };

        let cleaned: String = raw
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .chars()
            .take(NAME_LIMIT)
            .collect();

        let name = if cleaned.is_empty() {
            self.auto_name()
        } else {
            cleaned
        };

        if name == self.settings.borrow().device_name {
            return;
        }

        self.name.set(name.clone());
        self.settings.borrow_mut().device_name = name.clone();
        self.dirty.set(true);

        // 改名立刻广播出去，别等重新打开
        if let Some(discovery) = self.discovery.as_ref() {
            discovery.set_name(&name);
        }
    }

    /// 按语言、设备号与本机 IP 生成的默认昵称
    pub fn auto_name(&self) -> String {
        let ip = raven_core::naming::local_ipv4().unwrap_or(std::net::Ipv4Addr::LOCALHOST);
        let device_id = self.settings.borrow().device_id.clone();

        raven_core::naming::generate(self.lang.get_untracked(), &device_id, ip)
    }

    /// 换头像：编号随下一轮广播出去，0 = 回到首字符头像
    pub fn set_avatar(&self, id: u8) {
        let id = id.min(crate::avatar::COUNT);

        self.avatar.set(id);
        self.settings.borrow_mut().avatar_id = id;
        self.dirty.set(true);

        if let Some(discovery) = self.discovery.as_ref() {
            discovery.set_avatar(id);
        }
    }

    /// 本机局域网 IPv4；取不到就空串（资料页显示「—」）
    pub fn my_ipv4(&self) -> String {
        raven_core::naming::local_ipv4().map(|ip| ip.to_string()).unwrap_or_default()
    }

    /// 本机 IPv6；取不到就空串
    pub fn my_ipv6(&self) -> String {
        raven_core::naming::local_ipv6().map(|ip| ip.to_string()).unwrap_or_default()
    }

    pub fn set_dark(&self, dark: bool) {
        self.dark.set(dark);
        self.settings.borrow_mut().dark = dark;
        self.dirty.set(true);
    }

    pub fn set_pet(&self, enabled: bool) {
        log::info!("宠物开关 -> {enabled}");

        self.pet.set(enabled);
        self.settings.borrow_mut().pet_enabled = enabled;
        self.dirty.set(true);
    }

    /// 主面板钉住开关：钉住后不随失焦自动收起；
    /// 取消钉住时若前台已经是别的应用，立刻补一次收起。
    /// macOS 的菜单栏（Accessory）应用永远不会成为系统前台，
    /// 面板也一直是 App 的 key window——`on_focus_change` 不触发、
    /// `state().focused` 恒为 true，只能按「前台是不是本 App」判。
    pub fn set_pinned(&self, pinned: bool) {
        log::info!("面板钉住 -> {pinned}");

        self.pinned.set(pinned);
        self.settings.borrow_mut().panel_pinned = pinned;
        self.dirty.set(true);
        self.sync_panel_escape();

        if !pinned && crate::platform::foreground_is_other_process() {
            log::info!("取消钉住且前台已切走，收起面板");
            self.commit_name();

            if let Some(panel) = self.panel.borrow().as_ref() {
                panel.hide();
            }
        }
    }

    /// NSH 的 Popup 默认「Escape 关窗」，那条路径在平台层直接 dismiss，
    /// 不经过我们的失焦判断——钉住了照样一键没。所以把钉住状态同步成窗口属性。
    pub fn sync_panel_escape(&self) {
        let Some(panel) = self.panel.borrow().clone() else {
            return;
        };

        let mut attrs = nsh_core::desktop::WindowAttributes::default();
        attrs.close_on_escape = Some(!self.pinned.get_untracked());
        panel.set(attrs);
    }

    pub fn set_skin(&self, skin: Skin) {
        self.skin.set(skin);
        self.settings.borrow_mut().pet_skin = skin.key().to_string();
        self.dirty.set(true);
    }

    pub fn set_accepting(&self, accepting: bool) {
        self.accepting.set(accepting);
        self.settings.borrow_mut().accepting = accepting;
        self.dirty.set(true);

        if let Some(discovery) = self.discovery.as_ref() {
            discovery.set_accepting(accepting);
        }
    }

    pub fn save(&self) {
        let settings = self.settings.borrow();

        if let Some(db) = self.main_db.as_ref() {
            if let Err(error) = db.save_settings(&settings) {
                log::warn!("设置保存失败：{error}");
            }
        }

        self.dirty.set(false);
    }

    /// 有改动才落盘：由 800ms 的定时器调用（顺带把输入框里的昵称提交掉）
    pub fn save_if_dirty(&self) {
        self.commit_name();

        if self.dirty.get() {
            self.save();
        }
    }
    /// 消息行显示用的联系人名；手机来源用当前语言的「手机」。
    pub fn resolve_name(&self, id: &str) -> String {
        if id == "phone" {
            return raven_core::i18n::tr(self.lang.get()).fallback_phone.to_owned();
        }

        if let Some(peer) = self
            .peers
            .get_untracked()
            .into_iter()
            .find(|peer| peer.id == id)
        {
            return peer.name;
        }

        if let Some(name) = self
            .chat_contacts
            .get_untracked()
            .into_iter()
            .find(|chat| chat.peer_id == id)
            .map(|chat| chat.name)
            .filter(|name| !name.is_empty())
        {
            return name;
        }

        self.favorites
            .get_untracked()
            .into_iter()
            .find(|contact| contact.peer_id == id)
            .map(|contact| {
                if contact.name.is_empty() {
                    id.to_owned()
                } else {
                    contact.name
                }
            })
            .unwrap_or_else(|| id.to_owned())
    }

    /// 会话列表：每个联系人一条，按最新一条消息的时间倒序。
    /// 显示信息（名字/头像/在线）与未读数在这里补齐。
    pub fn conversations(&self) -> Vec<ConvRow> {
        // history 是普通 RefCell：读一下计数建立订阅，收发消息才会重绘列表
        let _tick = self.conv_tick.get();
        let unread = self.unread_by.get();

        let mut rows = {
            let history = self.history.borrow();
            conv_rows(&history, &unread, self.lang.get())
        };

        let devices: HashMap<String, Device> = self
            .contact_devices()
            .into_iter()
            .map(|device| (device.id.clone(), device))
            .collect();

        for row in &mut rows {
            row.name = self.resolve_name(&row.id);

            if let Some(device) = devices.get(&row.id) {
                row.avatar = device.avatar;
                row.platform = device.platform;
                row.online = device.online;
            } else if row.id == "phone" {
                // 手机来源（老的无设备号收件）：按手机设备渲染
                row.platform = Platform::Web;
            }
        }

        rows
    }

    /// 联系人视图：在线表 + 离线收藏 + 离线聊天联系人，按控制栏条件过滤并排序。
    /// 只在响应式上下文里调用：过滤条件与数据源都用跟踪读，改一个就重绘列表。
    pub fn contact_devices(&self) -> Vec<Device> {
        let peers = self.peers.get();
        let favorites = self.favorites.get();
        let chats = self.chat_contacts.get();
        let mut devices = peers.clone();

        // 离线收藏：平台优先取聊天记录，查不到按 Windows 兜底
        for contact in &favorites {
            if devices.iter().any(|device| device.id == contact.peer_id) {
                continue;
            }

            let platform = chats
                .iter()
                .find(|chat| chat.peer_id == contact.peer_id)
                .map(|chat| Platform::from_key(&chat.platform))
                .unwrap_or(Platform::Windows);

            devices.push(Device {
                id: contact.peer_id.clone(),
                name: if contact.name.is_empty() {
                    contact.peer_id.clone()
                } else {
                    contact.name.clone()
                },
                platform,
                ip: String::new(),
                port: 0,
                pk: String::new(),
                avatar: contact.avatar,
                trusted: true,
                online: false,
                seen_secs: 0,
            });
        }

        // 发过消息但离线的联系人：灰色、不可信
        for chat in &chats {
            if devices.iter().any(|device| device.id == chat.peer_id) {
                continue;
            }

            devices.push(Device {
                id: chat.peer_id.clone(),
                name: if chat.name.is_empty() {
                    chat.peer_id.clone()
                } else {
                    chat.name.clone()
                },
                platform: Platform::from_key(&chat.platform),
                ip: String::new(),
                port: 0,
                pk: String::new(),
                avatar: chat.avatar,
                trusted: false,
                online: false,
                seen_secs: 0,
            });
        }

        let filtered = filter_contacts(
            devices,
            &favorites,
            self.only_favorites.get(),
            &self.contact_filter.get(),
        );
        let history = self.history.borrow();

        sort_contacts(filtered, &favorites, &history)
    }
}

thread_local! {
    static STATE: OnceCell<Rc<State>> = const { OnceCell::new() };
}

/// 在根组件里初始化一次
pub fn init_state() -> Rc<State> {
    STATE.with(|cell| cell.get_or_init(|| Rc::new(State::new())).clone())
}

pub fn state() -> Rc<State> {
    STATE.with(|cell| cell.get().cloned().expect("状态尚未初始化"))
}

/// 发现表对比：名字/在线状态/IP 变了才值得重绘列表
fn same_peers(old: &[Device], new: &[Device]) -> bool {
    old.len() == new.len()
        && old.iter().zip(new).all(|(old, new)| {
            old.id == new.id
                && old.name == new.name
                && old.avatar == new.avatar
                && old.ip == new.ip
                && old.online == new.online
                && old.pk == new.pk
        })
}

/// 待确认列表对比：id/名字/大小/发送人变了才值得重绘
fn same_offers(old: &[raven_core::transfer::Offer], new: &[raven_core::transfer::Offer]) -> bool {
    old.len() == new.len()
        && old.iter().zip(new).all(|(old, new)| {
            old.id == new.id
                && old.name == new.name
                && old.size == new.size
                && old.from == new.from
                && old.state == new.state
        })
}

fn platform_key() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    }
}

/// 启动参数 `--lang=ko` > 设置里的 `lang_override` > 跟随系统
pub fn resolve_lang(settings: &Settings) -> Lang {
    if let Some(tag) =
        std::env::args().find_map(|arg| arg.strip_prefix("--lang=").map(String::from))
    {
        return Lang::from_tag(&tag);
    }

    settings
        .lang_override
        .as_deref()
        .map(Lang::from_tag)
        .unwrap_or_else(Lang::detect)
}

/// 会话列表的一行：一个联系人一条，摘要取最新一条消息
#[derive(Debug, Clone, PartialEq)]
pub struct ConvRow {
    pub id: String,
    pub name: String,
    /// 内置头像编号（0 = 按首字符渲染）
    pub avatar: u8,
    pub platform: Platform,
    pub online: bool,
    /// 最新一条消息的摘要（文件/图片/文字）
    pub preview: String,
    pub at: std::time::Instant,
    /// 未读消息数（红点角标）
    pub unread: u32,
}

/// 最新一条消息的会话摘要
fn preview_of(line: &ChatLine, lang: Lang) -> String {
    let t = raven_core::i18n::tr(lang);

    if line.recalled {
        return t.preview_recalled.to_owned();
    }

    let one_line = |text: &str| text.lines().collect::<Vec<_>>().join(" ");

    match (&line.file, &line.img) {
        (Some(_), _) => t.preview_file_tag.replace("{}", &one_line(&line.text)),
        (_, Some(_)) => t.preview_image_tag.to_owned(),
        _ => one_line(&line.text),
    }
}

/// 按 history 聚合会话行，按最新消息时间倒序；
/// 名字/头像等显示信息由调用方补齐
pub(crate) fn conv_rows(
    history: &HashMap<String, Vec<ChatLine>>,
    unread: &HashMap<String, u32>,
    lang: Lang,
) -> Vec<ConvRow> {
    let mut rows: Vec<ConvRow> = history
        .iter()
        .filter_map(|(id, lines)| {
            let last = lines.last()?;

            Some(ConvRow {
                id: id.clone(),
                name: id.clone(),
                avatar: 0,
                platform: Platform::Windows,
                online: false,
                preview: preview_of(last, lang),
                at: last.at,
                unread: unread.get(id).copied().unwrap_or(0),
            })
        })
        .collect();

    rows.sort_by_key(|row| std::cmp::Reverse(row.at));
    rows
}

/// 某联系人最后一次消息时间；没有记录返回 `None`
pub(crate) fn last_contact_at(
    history: &HashMap<String, Vec<ChatLine>>,
    id: &str,
) -> Option<std::time::Instant> {
    history
        .get(id)
        .and_then(|lines| lines.last().map(|line| line.at))
}

/// 联系人的最近联系时刻：优先取会话记录里的最后一条消息，
/// 会话记录不可用时退回持久化的 `chat_at`（Unix 秒）
fn last_contact_instant(
    history: &HashMap<String, Vec<ChatLine>>,
    chats: &[ChatContact],
    id: &str,
) -> Option<std::time::Instant> {
    if let Some(at) = last_contact_at(history, id) {
        return Some(at);
    }

    let chat_at = chats.iter().find(|chat| chat.peer_id == id)?.chat_at;
    if chat_at == 0 {
        return None;
    }

    let now_wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let ago = now_wall.saturating_sub(chat_at);

    std::time::Instant::now().checked_sub(std::time::Duration::from_secs(ago))
}

/// 环形联系人排序：最近联系时间倒序（越近越靠前），没聊过的排最后；
/// 同一时刻在线的排前面，再按名字兜底保证顺序稳定
fn sort_ring_devices(
    devices: &mut [Device],
    history: &HashMap<String, Vec<ChatLine>>,
    chats: &[ChatContact],
) {
    devices.sort_by(|a, b| {
        let key = |device: &Device| {
            let at = last_contact_instant(history, chats, &device.id);

            (
                at.is_none(),
                std::cmp::Reverse(at),
                !device.online,
                device.name.clone(),
            )
        };

        key(a).cmp(&key(b))
    });
}

/// 点开在线联系人主动同步是否到点：从未同步过、或距上次同步已满 10s
fn peer_sync_due(last: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    last.is_none_or(|at| now.saturating_duration_since(at) >= PEER_SYNC_EVERY)
}

fn is_favorite(favorites: &[raven_core::contacts::Contact], id: &str) -> bool {
    favorites.iter().any(|contact| contact.peer_id == id)
}

/// 在线 → 已收藏 → 聊过 → 最近联系 → 名字
pub(crate) fn sort_contacts(
    mut devices: Vec<Device>,
    favorites: &[raven_core::contacts::Contact],
    history: &HashMap<String, Vec<ChatLine>>,
) -> Vec<Device> {
    devices.sort_by(|a, b| {
        let key = |device: &Device| {
            let last = last_contact_at(history, &device.id);

            (
                !device.online,
                !is_favorite(favorites, &device.id),
                last.is_none(),
                std::cmp::Reverse(last),
                device.name.clone(),
            )
        };

        key(a).cmp(&key(b))
    });

    devices
}

/// 收藏勾选与本地打字过滤；过滤只看名字/id，不碰消息记录
pub(crate) fn filter_contacts(
    devices: Vec<Device>,
    favorites: &[raven_core::contacts::Contact],
    only_favorites: bool,
    filter: &str,
) -> Vec<Device> {
    let needle = filter.trim().to_lowercase();

    devices
        .into_iter()
        .filter(|device| !only_favorites || is_favorite(favorites, &device.id))
        .filter(|device| {
            needle.is_empty()
                || device.name.to_lowercase().contains(&needle)
                || device.id.to_lowercase().contains(&needle)
        })
        .collect()
}

/// 解码图片文件并縮到最长边 `max_side` 内；解不开（坏文件/不认识的格式）返回 None
fn decode_thumb(path: &std::path::Path, max_side: u32) -> Option<Thumb> {
    let bytes = std::fs::read(path).ok()?;
    let decoded = image::load_from_memory(&bytes).ok()?;
    let width = decoded.width();
    let height = decoded.height();

    if width == 0 || height == 0 {
        return None;
    }

    let scale = (max_side as f32 / width.max(height) as f32).min(1.0);
    let side_w = ((width as f32 * scale).round() as u32).max(1);
    let side_h = ((height as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(
        &decoded.to_rgba8(),
        side_w,
        side_h,
        image::imageops::FilterType::Triangle,
    );

    Some(Thumb {
        width,
        height,
        side_w,
        side_h,
        rgba: Arc::from(resized.into_raw()),
    })
}

/// 行状态 ↔ 库里的整数编码
fn status_code(status: LineStatus) -> i32 {
    match status {
        LineStatus::Sending => 0,
        LineStatus::Sent => 1,
        LineStatus::Failed => 2,
        LineStatus::Rejected => 3,
    }
}

/// Instant 落成 Unix 毫秒：以「现在」为锚点反推
fn epoch_ms(at: std::time::Instant) -> i64 {
    let now = std::time::Instant::now();
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|span| span.as_millis() as i64)
        .unwrap_or(0);

    if at >= now {
        wall
    } else {
        wall - now.duration_since(at).as_millis() as i64
    }
}

/// 反过来：把库里的时间戳换成本次进程的 Instant（早于进程启动的按现在算）
fn instant_from_ms(ms: i64) -> std::time::Instant {
    let now = std::time::Instant::now();
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|span| span.as_millis() as i64)
        .unwrap_or(0);
    let delta = (wall - ms).max(0) as u64;

    now.checked_sub(std::time::Duration::from_millis(delta))
        .unwrap_or(now)
}

/// 启动时把库里的记录摊回「联系人 → 消息列表」，并给出下一个可用行号。
///
/// 上次退出时还停在「发送中」的行已经不可能再送达，恢复成失败态，
/// 让界面给出重试按钮。
fn load_history(rows: Vec<StoredMessage>) -> (HashMap<String, Vec<ChatLine>>, u64) {
    let mut history: HashMap<String, Vec<ChatLine>> = HashMap::new();
    let mut max_id = 0u64;

    for row in rows {
        let id = row.id.max(0) as u64;
        max_id = max_id.max(id);

        let status = match row.status {
            1 => LineStatus::Sent,
            2 => LineStatus::Failed,
            3 => LineStatus::Rejected,
            _ => LineStatus::Failed,
        };

        let file = row
            .file_name
            .map(|name| (name, row.file_path.map(std::path::PathBuf::from).unwrap_or_default()));

        history
            .entry(row.peer_id)
            .or_default()
            .push(ChatLine {
                outgoing: row.outgoing,
                text: row.text,
                at: instant_from_ms(row.at_ms),
                id,
                status,
                mid: row.mid,
                file,
                img: row.img_path.map(std::path::PathBuf::from),
                reply: match (row.reply_id, row.reply_text) {
                    (Some(id), Some(text)) => Some(ReplyRef {
                        id: id.max(0) as u64,
                        text,
                    }),
                    _ => None,
                },
                viewed_at: row.viewed_at,
                recalled: row.recalled,
            });
    }

    (history, max_id + 1)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::model::Platform;

    fn device(id: &str, online: bool) -> Device {
        Device {
            id: id.to_owned(),
            name: id.to_owned(),
            platform: Platform::Windows,
            ip: String::new(),
            port: 0,
            pk: String::new(),
            avatar: 0,
            trusted: false,
            online,
            seen_secs: 0,
        }
    }

    fn contact(id: &str) -> raven_core::contacts::Contact {
        raven_core::contacts::Contact {
            peer_id: id.to_owned(),
            name: id.to_owned(),
            avatar: 0,
            favorited_at: 0,
        }
    }

    fn line_at(at: Instant) -> ChatLine {
        ChatLine {
            outgoing: false,
            text: String::new(),
            at,
            id: 0,
            status: LineStatus::Sent,
            mid: String::new(),
            file: None,
            img: None,
            reply: None,
            viewed_at: 0,
            recalled: false,
        }
    }

    fn chat(id: &str, chat_at: u64) -> ChatContact {
        ChatContact {
            peer_id: id.to_owned(),
            name: id.to_owned(),
            avatar: 0,
            platform: "windows".to_owned(),
            chat_at,
        }
    }

    #[test]
    fn conversations_are_sorted_newest_first() {
        let now = Instant::now();
        let mut history = HashMap::new();

        history.insert(
            "a".to_owned(),
            vec![ChatLine {
                outgoing: false,
                text: "旧消息".to_owned(),
                at: now - Duration::from_secs(60),
                id: 0,
                status: LineStatus::Sent,
                mid: String::new(),
                file: None,
                img: None,
                reply: None,
                viewed_at: 0,
                recalled: false,
            }],
        );
        history.insert(
            "b".to_owned(),
            vec![
                ChatLine {
                    outgoing: true,
                    text: "更早的消息".to_owned(),
                    at: now - Duration::from_secs(30),
                    id: 1,
                    status: LineStatus::Sent,
                    mid: String::new(),
                    file: None,
                    img: None,
                    reply: None,
                    viewed_at: 0,
                    recalled: false,
                },
                ChatLine {
                    outgoing: false,
                    text: "新消息".to_owned(),
                    at: now - Duration::from_secs(2),
                    id: 2,
                    status: LineStatus::Sent,
                    mid: String::new(),
                    file: None,
                    img: None,
                    reply: None,
                    viewed_at: 0,
                    recalled: false,
                },
            ],
        );

        let mut unread = HashMap::new();
        unread.insert("b".to_owned(), 3u32);

        let rows = conv_rows(&history, &unread, Lang::ZhHans);

        // 每个联系人一条会话，按各自最新一条消息倒序（不论谁发给谁）
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "b");
        assert_eq!(rows[0].preview, "新消息");
        assert_eq!(rows[0].unread, 3);
        assert_eq!(rows[1].id, "a");
        assert_eq!(rows[1].unread, 0);
    }

    #[test]
    fn contacts_sort_online_favorite_then_recent() {
        let now = Instant::now();
        let mut history = HashMap::new();

        history.insert(
            "recent-offline".to_owned(),
            vec![ChatLine {
                outgoing: false,
                text: "聊过".to_owned(),
                at: now - Duration::from_secs(10),
                id: 0,
                status: LineStatus::Sent,
                mid: String::new(),
                file: None,
                img: None,
                reply: None,
                viewed_at: 0,
                recalled: false,
            }],
        );

        let devices = vec![
            device("never-offline", false),
            device("recent-offline", false),
            device("fav-offline", false),
            device("online", true),
        ];
        let favorites = vec![contact("fav-offline")];

        let sorted = sort_contacts(devices, &favorites, &history);
        let ids: Vec<&str> = sorted.iter().map(|d| d.id.as_str()).collect();

        assert_eq!(
            ids,
            vec!["online", "fav-offline", "recent-offline", "never-offline"]
        );
    }

    #[test]
    fn recalled_line_hides_its_content_in_the_list() {
        let line = ChatLine {
            outgoing: false,
            text: "不想留着的原文".to_owned(),
            at: Instant::now(),
            id: 0,
            status: LineStatus::Sent,
            mid: "dev-1".to_owned(),
            file: None,
            img: None,
            reply: None,
            viewed_at: 0,
            recalled: true,
        };

        // 会话列表只剩占位文案，原文不再露出
        assert_eq!(preview_of(&line, Lang::ZhHans), "撤回了一条消息");
    }

    #[test]
    fn ring_devices_sort_by_recent_contact_desc() {
        let now = Instant::now();
        let mut history = HashMap::new();
        history.insert(
            "second".to_owned(),
            vec![line_at(now - Duration::from_secs(60))],
        );
        history.insert(
            "first".to_owned(),
            vec![line_at(now - Duration::from_secs(5))],
        );
        let chats = vec![chat("second", 100), chat("first", 200)];

        let mut devices = vec![
            device("never-online", true),
            device("second", true),
            device("first", true),
            device("never-chat", true),
        ];

        sort_ring_devices(&mut devices, &history, &chats);
        let ids: Vec<&str> = devices.iter().map(|d| d.id.as_str()).collect();

        // 最近联系的在最前，其次按时间倒序；没聊过的排最后（在线的靠前、按名字）
        assert_eq!(ids, vec!["first", "second", "never-chat", "never-online"]);
    }

    #[test]
    fn peer_sync_is_throttled_to_ten_seconds() {
        let now = Instant::now();

        assert!(peer_sync_due(None, now));
        assert!(!peer_sync_due(Some(now), now));
        assert!(!peer_sync_due(Some(now), now + Duration::from_secs(9)));
        assert!(peer_sync_due(Some(now), now + PEER_SYNC_EVERY));
    }

    #[test]
    fn filter_contacts_honors_favorite_and_text() {
        let devices = vec![device("小王", true), device("小李", false)];
        let favorites = vec![contact("小王")];

        let all = filter_contacts(devices.clone(), &favorites, false, "");
        assert_eq!(all.len(), 2);

        let only_fav = filter_contacts(devices.clone(), &favorites, true, "");
        assert_eq!(only_fav.len(), 1);
        assert_eq!(only_fav[0].id, "小王");

        let filtered = filter_contacts(devices, &favorites, false, "李");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, "小李");
    }

}
