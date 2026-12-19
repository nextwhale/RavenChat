//! 系统截图：尽量调用各平台自带的截图工具，结果进输入框上方的待发区。
//!
//! Windows 用 Snipping Tool 把选区放到剪贴板，再读 CF_BITMAP 转成 PNG；
//! macOS / Linux 让系统工具直接把选区存成临时 PNG，再读文件；
//! 鸿蒙没有第三方可调用的框选截图 API，改为读取系统截屏落在剪贴板里的图。
//! 各平台最后都走 `State::add_pasted_images`，复用图片的大小限制、缩略图与发送链路。

use std::rc::Rc;
use std::time::{Duration, Instant};

#[cfg(any(target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
use std::path::PathBuf;
#[cfg(any(target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
use std::time::{SystemTime, UNIX_EPOCH};

use nsh_core::prelude::PastedFile;
use raven_core::i18n::tr;

use crate::state::{state, State};

/// 用户一直不框选时别无限等下去
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(120);

/// 点聊天窗口的截图按钮
pub fn take_screenshot() {
    let s = state();
    if !s.begin_screenshot() {
        return;
    }

    // 系统截图工具会抢焦点；跟文件选择框一样，别让面板因此收起
    s.file_picking.set(true);

    #[cfg(target_os = "windows")]
    let started = windows::start(&s);
    #[cfg(target_os = "macos")]
    let started = file_tool::start_macos(&s);
    // 鸿蒙 target 的 target_os 也是 linux，必须按 target_env 排除
    #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
    let started = file_tool::start_linux(&s);
    #[cfg(target_env = "ohos")]
    let started = ohos::start(&s);
    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        all(target_os = "linux", not(target_env = "ohos")),
        target_env = "ohos"
    )))]
    let started = false;

    if !started {
        finish(&s, false);
    }
}

/// 结束一次截图：恢复焦点判断，失败时给一句一次性提示
fn finish(s: &Rc<State>, ok: bool) {
    s.end_screenshot();

    if !ok {
        let message = tr(s.lang.get_untracked()).notice_screenshot_failed;
        s.set_notice(message);
    }
}

/// 把截图交给现有的待发图片管线
fn deliver(s: &Rc<State>, png: Vec<u8>) {
    if png.is_empty() {
        finish(s, false);
        return;
    }

    s.add_pasted_images(
        vec![PastedFile::new("screenshot.png", "image/png", png)],
        Vec::new(),
    );
    finish(s, true);
}

/// 系统工具用的临时 PNG：放在本 App 的 cache/tmp，进程号 + 纳秒时间戳避免撞名
#[cfg(any(target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
fn temp_png() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();

    state()
        .temp_cache_dir()
        .join(format!("screenshot-{}-{nanos}.png", std::process::id()))
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::io::Cursor;
    use std::num::NonZeroU32;
    use std::process::Command;

    use clipboard_win::{formats, get_clipboard, is_format_avail, seq_num};

    pub(super) fn start(s: &Rc<State>) -> bool {
        let before = seq_num();

        if !spawn_tool() {
            return false;
        }

        poll_clipboard(s.clone(), before, Instant::now() + CAPTURE_TIMEOUT);
        true
    }

    /// 新版 Snipping Tool 支持 `/clipboard`；老系统退回 `ms-screenclip:` URI，
    /// 两者都是把选区复制到剪贴板。
    fn spawn_tool() -> bool {
        if Command::new("SnippingTool.exe")
            .arg("/clipboard")
            .spawn()
            .is_ok()
        {
            return true;
        }

        Command::new("cmd")
            .args(["/C", "start", "", "ms-screenclip:"])
            .spawn()
            .is_ok()
    }

    /// 剪贴板序号变化且有位图时，才认为是用户完成了截图
    fn poll_clipboard(s: Rc<State>, before: Option<NonZeroU32>, deadline: Instant) {
        let changed = match (before, seq_num()) {
            (Some(a), Some(b)) => a != b,
            (None, Some(_)) => true,
            _ => false,
        };

        if changed && is_format_avail(formats::CF_BITMAP) {
            match read_png() {
                Ok(png) => {
                    deliver(&s, png);
                    return;
                }
                Err(err) => {
                    log::warn!("读取截图剪贴板失败：{err}");
                    finish(&s, false);
                    return;
                }
            }
        }

        if Instant::now() >= deadline {
            finish(&s, false);
            return;
        }

        nsh_core::element::set_timeout(Duration::from_millis(250), move || {
            poll_clipboard(s, before, deadline);
        });
    }

    /// clipboard-win 给的是 BMP，项目里已经启用了 image 的 bmp/png，直接转 PNG
    fn read_png() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let bmp: Vec<u8> = get_clipboard(formats::Bitmap)?;
        let image = image::load_from_memory(&bmp)?;
        let mut png = Vec::new();
        image.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
        Ok(png)
    }
}

#[cfg(target_env = "ohos")]
mod ohos {
    use super::*;
    use base64::Engine;
    use nsh_core::element::{clipboard_image, set_timeout, spawn};
    use std::cell::Cell;
    use std::rc::Rc;

    /// 鸿蒙第三方应用无法拉起系统框选截图界面：`@ohos.screenshot` 是
    /// systemapi（ohos.permission.CAPTURE_SCREEN，仅系统应用可用）。
    /// 这里让系统截屏快捷键把图放进剪贴板，再用 NSH 的 PasteButton
    /// 授权读取（`clipboard_image` 在鸿蒙端会弹粘贴确认）。
    pub(super) fn start(s: &Rc<State>) -> bool {
        s.set_notice(tr(s.lang.get_untracked()).notice_screenshot_hint);

        // 用户可能一直不点粘贴，跟桌面端一样给一个超时
        let done = Rc::new(Cell::new(false));
        let timer_done = done.clone();
        let timer_state = s.clone();
        set_timeout(CAPTURE_TIMEOUT, move || {
            if !timer_done.replace(true) {
                finish(&timer_state, false);
            }
        });

        let s = s.clone();
        spawn(async move {
            let image = clipboard_image().await;
            if done.replace(true) {
                return;
            }
            match image {
                Some(image) => match decode_png(&image.url) {
                    Some(png) => deliver(&s, png),
                    None => finish(&s, false),
                },
                None => finish(&s, false),
            }
        });
        true
    }

    /// NSH 的剪贴板图片是 `data:image/png;base64,...`，解出 PNG 字节即可复用待发区
    fn decode_png(uri: &str) -> Option<Vec<u8>> {
        let (head, encoded) = uri.split_once(',')?;
        if !head.starts_with("data:image/") || !head.contains("base64") {
            return None;
        }
        use base64::engine::general_purpose::STANDARD;
        STANDARD.decode(encoded).ok()
    }
}

#[cfg(any(target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
mod file_tool {
    use super::*;
    use std::process::Command;

    #[cfg(target_os = "macos")]
    pub(super) fn start_macos(s: &Rc<State>) -> bool {
        let path = temp_png();

        // -i 交互框选，-x 不发声，-t png 落盘；不碰剪贴板
        let started = Command::new("screencapture")
            .args(["-i", "-x", "-t", "png"])
            .arg(&path)
            .spawn()
            .is_ok();

        if !started {
            return false;
        }

        poll_file(s.clone(), path, 0, Instant::now() + CAPTURE_TIMEOUT);
        true
    }

    #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
    pub(super) fn start_linux(s: &Rc<State>) -> bool {
        let path = temp_png();
        let Some(mut command) = linux_command(&path) else {
            return false;
        };

        if command.spawn().is_err() {
            return false;
        }

        poll_file(s.clone(), path, 0, Instant::now() + CAPTURE_TIMEOUT);
        true
    }

    /// Linux 没有统一的截图命令，按桌面环境逐个挑现成的系统工具。
    /// 全都要求「交互式框选 + 写到指定文件」，这样不依赖剪贴板。
    #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
    fn linux_command(path: &PathBuf) -> Option<Command> {
        let file = path.to_string_lossy().to_string();

        if which("gnome-screenshot") {
            let mut command = Command::new("gnome-screenshot");
            command.args(["-a", "-f", file.as_str()]);
            return Some(command);
        }

        if which("flameshot") {
            let mut command = Command::new("flameshot");
            command.args(["gui", "-p", file.as_str()]);
            return Some(command);
        }

        if which("spectacle") {
            let mut command = Command::new("spectacle");
            command.args(["-b", "-r", "-o", file.as_str()]);
            return Some(command);
        }

        // Wayland (wlroots)：slurp 负责选区，grim 按选区截图
        if which("grim") && which("slurp") {
            let mut command = Command::new("sh");
            command.args([
                "-c",
                "grim -g \"$(slurp)\" \"$1\"",
                "sh",
                file.as_str(),
            ]);
            return Some(command);
        }

        if which("scrot") {
            let mut command = Command::new("scrot");
            command.args(["-s", file.as_str()]);
            return Some(command);
        }

        if which("maim") {
            let mut command = Command::new("maim");
            command.args(["-s", file.as_str()]);
            return Some(command);
        }

        None
    }

    #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
    fn which(name: &str) -> bool {
        Command::new("which")
            .arg(name)
            .output()
            .map(|out| out.status.success())
            .unwrap_or(false)
    }

    /// 文件连续两次轮询大小一致才认定写完，避免读到半张图
    fn poll_file(s: Rc<State>, path: PathBuf, last_len: u64, deadline: Instant) {
        let len = std::fs::metadata(&path)
            .map(|meta| meta.len())
            .unwrap_or(0);

        if len > 0 && len == last_len {
            let bytes = std::fs::read(&path).unwrap_or_default();
            let _ = std::fs::remove_file(&path);
            deliver(&s, bytes);
            return;
        }

        if Instant::now() >= deadline {
            let _ = std::fs::remove_file(&path);
            finish(&s, false);
            return;
        }

        nsh_core::element::set_timeout(Duration::from_millis(200), move || {
            poll_file(s, path, len, deadline);
        });
    }
}
