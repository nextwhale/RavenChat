//! 系统外壳：打开文件、在文件管理器里显示文件。
//!
//! Windows 用 ShellExecuteW（GUI 调用，不闪控制台）；
//! macOS 用 /usr/bin/open（-R 即 Finder 里显示）；Linux/鸿蒙 xdg-open。

#[cfg(target_os = "windows")]
pub fn open_path(path: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &std::ffi::OsStr| {
        s.encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let file = wide(path.as_os_str());

    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open".as_ref()).as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// 在资源管理器里选中该文件
#[cfg(target_os = "windows")]
pub fn reveal_path(path: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &std::ffi::OsStr| {
        s.encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    // /select, 带逗号：explorer 只定位选中该文件，不打开它
    let args = format!("/select,\"{}\"", path.display());

    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open".as_ref()).as_ptr(),
            wide("explorer.exe".as_ref()).as_ptr(),
            wide(args.as_ref()).as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(target_os = "macos")]
pub fn open_path(path: &std::path::Path) {
    let _ = std::process::Command::new("/usr/bin/open").arg(path).spawn();
}

#[cfg(target_os = "macos")]
pub fn reveal_path(path: &std::path::Path) {
    let _ = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .spawn();
}

#[cfg(all(target_os = "linux", not(target_env = "ohos")))]
pub fn open_path(path: &std::path::Path) {
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

#[cfg(all(target_os = "linux", not(target_env = "ohos")))]
pub fn reveal_path(path: &std::path::Path) {
    let dir = path.parent().unwrap_or(path);
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

#[cfg(target_env = "ohos")]
pub fn open_path(_path: &std::path::Path) {}

#[cfg(target_env = "ohos")]
pub fn reveal_path(_path: &std::path::Path) {}
