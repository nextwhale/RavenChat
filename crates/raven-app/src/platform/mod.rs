//! 平台差异：桌宠的透明浮窗。
//!
//! 桌宠需要逐像素 alpha 与「透明处点击穿透」，NSH 的窗口模型给不了，
//! 所以三端都保留一个独立窗口：Windows 是分层窗口线程，macOS 是
//! 非不透明的 AppKit 窗口 + 定时器。

pub mod overlay;
pub mod screenshot;

/// 前台窗口是不是别的进程的（用来收起自己的弹窗，不依赖焦点事件）
#[cfg(target_os = "windows")]
pub fn foreground_is_other_process() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    unsafe {
        let hwnd = GetForegroundWindow();

        if hwnd.is_null() {
            return false;
        }

        let mut pid = 0u32;

        GetWindowThreadProcessId(hwnd, &mut pid);

        pid != 0 && pid != GetCurrentProcessId()
    }
}

/// 前台 App 的稳定标识：优先 bundleIdentifier，没有就用 localizedName。
///
/// 调用点在引擎线程（pump 每帧），不能要求主线程；NSWorkspace 的这几个
/// 类方法与 NSRunningApplication 的只读属性都是线程安全的。直接用 objc
/// 消息，避开 objc2-app-kit 对 MainThreadMarker 的约束。
#[cfg(target_os = "macos")]
pub fn foreground_app_id() -> Option<String> {
    use nsh_platform_macos::objc2::{msg_send, runtime::AnyClass, runtime::AnyObject};

    // SAFETY: NSWorkspace 是 AppKit 公开的线程安全 API。
    unsafe {
        let Some(cls) = AnyClass::get(c"NSWorkspace") else {
            return None;
        };
        let workspace: *mut AnyObject = msg_send![cls, sharedWorkspace];

        if workspace.is_null() {
            return None;
        }

        let front: *mut AnyObject = msg_send![workspace, frontmostApplication];

        if front.is_null() {
            return None;
        }

        let id: *mut AnyObject = msg_send![front, bundleIdentifier];

        if let Some(id) = ns_string(id) {
            return Some(id);
        }

        // 没有 bundle id（开发运行）：退回进程名
        let name: *mut AnyObject = msg_send![front, localizedName];
        ns_string(name)
    }
}

#[cfg(target_os = "macos")]
pub fn foreground_is_other_process() -> bool {
    foreground_app_id()
        .as_deref()
        .is_some_and(|id| id != APP_ID && id != "RavenChat")
}

/// `NSString` 指针 → Rust `String`
///
/// SAFETY: `ptr` 必须是有效的 `NSString`（或空）。
#[cfg(target_os = "macos")]
unsafe fn ns_string(ptr: *mut nsh_platform_macos::objc2::runtime::AnyObject) -> Option<String> {
    use nsh_platform_macos::objc2_foundation::NSString;

    if ptr.is_null() {
        return None;
    }

    let string: &NSString = unsafe { &*(ptr as *const NSString) };
    Some(string.to_string())
}

/// 与 `app_id`（`main.rs` 的 AppOptions / bundle 的 CFBundleIdentifier）一致
#[cfg(target_os = "macos")]
const APP_ID: &str = "com.qingchuan.local-sender";

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn foreground_is_other_process() -> bool {
    false
}
