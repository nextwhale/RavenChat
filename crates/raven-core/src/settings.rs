//! 设置的默认值与路径：数据目录用应用英文名，改名后目录跟着变。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 身份标识：首次启动生成后不再变，改名不影响
    pub device_id: String,
    pub device_name: String,
    /// 仅调试用；`None` = 跟随系统语言
    pub lang_override: Option<String>,
    pub download_dir: PathBuf,
    pub pet_enabled: bool,
    /// "raven" | "kangaroo" | "whale" | "boat"
    pub pet_skin: String,
    pub pet_position: Option<(f32, f32)>,
    pub dark: bool,
    pub accepting: bool,
    pub accept_trusted: bool,
    pub notify: bool,
    pub subnets: Vec<String>,
    /// X25519 私钥（hex）：端到端加密的身份密钥，首次启动生成后不再变
    pub crypto_sk: String,
    /// X25519 公钥（hex）：随局域网广播分发
    pub crypto_pk: String,
    /// 内置头像编号（1..=20）；0 = 用昵称首字符当头像
    pub avatar_id: u8,
    /// 主面板钉住：不随失焦自动收起
    pub panel_pinned: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let device_id = default_device_id().to_string();
        let lang = crate::i18n::Lang::detect();
        let ip = crate::naming::local_ipv4().unwrap_or(std::net::Ipv4Addr::LOCALHOST);

        Self {
            device_name: crate::naming::generate(lang, &device_id, ip),
            device_id,
            lang_override: None,
            download_dir: default_download_dir(),
            pet_enabled: true,
            pet_skin: "raven".to_string(),
            pet_position: None,
            dark: true,
            accepting: true,
            accept_trusted: true,
            notify: true,
            // 阶段 3 填默认私有网段
            subnets: Vec::new(),
            crypto_sk: String::new(),
            crypto_pk: String::new(),
            avatar_id: 0,
            panel_pinned: false,
        }
    }
}

/// 配置目录：`%APPDATA%\{应用英文名}`，其余平台 `~/.{应用英文名}`。
///
/// 目录名取自 i18n 的英文名，改应用名只需要改 `en.rs` 一处；
/// 首次调用时把旧版「Raven」「轻传」目录整体搬过来，老用户的记录不丢。
pub fn app_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();

    DIR.get_or_init(|| {
        let name = crate::i18n::english_name();
        // 鸿蒙沙箱里没有 APPDATA/HOME，入口用 NSH 的 data_dir 覆盖到这里
        let dir = match std::env::var_os("RAVEN_DATA_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => match std::env::var_os("APPDATA") {
                Some(appdata) => PathBuf::from(appdata).join(name),
                None => home().join(format!(".{name}")),
            },
        };

        migrate_legacy_dirs(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
    .clone()
}

/// 旧版数据目录（改名前的历史名字冻结在这里，不跟着应用名走）
fn legacy_app_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(&appdata).join("Raven"));
        dirs.push(PathBuf::from(&appdata).join("LightSend"));
        dirs.push(PathBuf::from(appdata).join("轻传"));
    }

    dirs.push(home().join(".Raven"));
    dirs.push(home().join(".LightSend"));
    dirs.push(home().join(".轻传"));
    dirs
}

/// 新目录还没有数据时，把旧目录整个搬过来；搬不动就逐文件复制
fn migrate_legacy_dirs(target: &Path) {
    let empty = std::fs::read_dir(target)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(true);

    if !empty {
        return;
    }

    for old in legacy_app_dirs() {
        if !old.is_dir() || old == target {
            continue;
        }

        if std::fs::rename(&old, target).is_ok() {
            log::info!("数据目录迁移：{} -> {}", old.display(), target.display());
            return;
        }

        // 跨盘或占用时退化为逐文件复制
        let Ok(entries) = std::fs::read_dir(&old) else {
            continue;
        };

        let mut copied = false;

        for entry in entries.flatten() {
            let path = entry.path();

            if !path.is_file() {
                continue;
            }

            let Some(name) = path.file_name() else {
                continue;
            };

            if std::fs::copy(&path, target.join(name)).is_ok() {
                copied = true;
            }
        }

        if copied {
            log::info!("数据目录迁移（复制）：{} -> {}", old.display(), target.display());
            return;
        }
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_download_dir() -> PathBuf {
    // 收件目录两平台统一：下载目录/<应用英文名>/received，
    // 英文名取自 i18n（应用改名后目录跟着变）；
    // 鸿蒙沙箱没有下载目录，收件目录放在应用数据目录下
    if std::env::var_os("RAVEN_DATA_DIR").is_some() {
        return app_dir().join("received");
    }

    home()
        .join("Downloads")
        .join(crate::i18n::english_name())
        .join("received")
}

/// 旧版默认收件目录（迁移用）：历史名字冻结在这里，应用改名也不跟着变
pub fn legacy_download_dirs() -> Vec<PathBuf> {
    let downloads = home().join("Downloads");

    vec![
        downloads.join("Raven"),
        downloads.join("Raven").join("received"),
        downloads.join("LightSend"),
        downloads.join("LightSend").join("received"),
        downloads.join("轻传"),
        downloads.join("轻传").join("received"),
    ]
}

/// 应用缓存根目录：收件目录 received 的相邻文件夹 `../cache`
pub fn cache_dir(download_dir: &Path) -> PathBuf {
    download_dir
        .parent()
        .unwrap_or(download_dir)
        .join("cache")
}

/// 图片消息缓存目录：`../cache/imgs`
pub fn image_cache_dir(download_dir: &Path) -> PathBuf {
    cache_dir(download_dir).join("imgs")
}

/// 临时文件缓存目录：`../cache/tmp`（截图等中间产物放这里）
pub fn temp_cache_dir(download_dir: &Path) -> PathBuf {
    cache_dir(download_dir).join("tmp")
}

/// 常见图片扩展名；命中即按图片消息收发
pub fn is_image_ext(name: &str) -> bool {
    let Some(ext) = name.rsplit_once('.').map(|(_, ext)| ext) else {
        return false;
    };

    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    )
}

/// 该路径是不是图片文件
///
/// 名字统一按 UTF-8（无法解码的字节用替换符顶上）判扩展名：
/// Windows 上来路不明的文件名不一定能 `to_str()`，否则图片会被当成普通文件发。
pub fn is_image_path(path: &Path) -> bool {
    path.file_name()
        .map(|name| is_image_ext(name.to_string_lossy().as_ref()))
        .unwrap_or(false)
}

/// 进程内只生成一次：`Settings::default()` 被多处调用时保持同一个身份
fn default_device_id() -> &'static str {
    static DEVICE_ID: OnceLock<String> = OnceLock::new();
    DEVICE_ID.get_or_init(new_device_id)
}

fn new_device_id() -> String {
    use std::hash::{Hash, Hasher};
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);

    let mut first = std::collections::hash_map::DefaultHasher::new();
    (nanos, std::process::id()).hash(&mut first);

    let mut second = std::collections::hash_map::DefaultHasher::new();
    (nanos.rotate_left(17), std::process::id(), crate::i18n::english_name()).hash(&mut second);

    format!("{:016x}{:016x}", first.finish(), second.finish())
}
