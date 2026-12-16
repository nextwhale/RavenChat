//! 桌宠窗口的跨平台门面：同一套场景与事件，平台各自负责透明呈现。
//!
//! Windows 用 WS_EX_LAYERED + `UpdateLayeredWindow`；macOS 用非不透明的
//! AppKit 窗口把 tiny-skia 的预乘位图画进 CGImage。两者都要求逐像素 alpha
//! 与「透明处点击穿透」，NSH 自己的窗口模型给不了。

mod paint;
mod pet;
mod text;

#[cfg(target_os = "windows")]
mod win;
#[cfg(target_os = "windows")]
use win as backend;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as backend;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod backend {
    use super::{Event, Scene};

    pub fn start(_: Scene, _: Option<(f32, f32)>) {}
    pub fn update(_: Scene) {}
    pub fn poll() -> Vec<Event> {
        Vec::new()
    }
    pub fn set_visible(_: bool) {}
}

pub use paint::{Bubble, Peer, Ring, Scene, RING_MAX};

/// 主线程消费的鼠标事件；坐标都是**屏幕物理像素**
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// 点了一下宠物本体（展开 / 收起环形）
    Click,
    /// 快速连点两下宠物本体：打开主窗口
    DoubleClick,
    /// 点到未读气泡：打开消息面板
    BubbleClick,
    /// 右键（macOS 后端还在用；Windows 在窗口线程直接弹原生菜单）
    RightClick { x: f32, y: f32 },
    /// 宠物右键菜单的选项：1=主窗口，10..=12=宠物皮肤
    MenuAction(u32),
    /// 拖动结束后的窗口左上角
    Moved { x: f32, y: f32 },
    /// 点中环形里第 n 个头像
    PeerClicked(usize),
    /// 环形展开时点到了别处（桌面 / 别的窗口），应收起
    Dismiss,
    /// 系统文件拖入宠物窗口：主线程展开环形并暂存路径（两个后端都会发）
    DragFiles(Vec<std::path::PathBuf>),
    /// 拖拽离开了窗口：收起环形
    DragLeave,
    /// 拖拽松手：`Some(n)` = 落在第 n 个头像上，把文件发给该联系人
    FileDropped(Option<usize>),
}

pub fn start(scene: Scene, position: Option<(f32, f32)>) {
    backend::start(scene, position);
}

pub fn update(scene: Scene) {
    backend::update(scene);
}

pub fn poll() -> Vec<Event> {
    backend::poll()
}

pub fn set_visible(visible: bool) {
    backend::set_visible(visible);
}

/// 左键在自有窗口之外完成了一次点击（按下与抬起都在外面，且没拖拽）。
///
/// 只有 macOS 需要：后台 App 的窗口在 AppKit 眼里从来不是 key window，
/// 失焦事件收不到，「点外面收起」只能自己采样全局鼠标。
/// `rects` 是面板等自有窗口的逻辑矩形（左上原点）；`shown` 是面板这次出现的时刻，
/// 比它更早的按下（点托盘把面板叫出来的那一下）不算点了外面。
#[cfg(target_os = "macos")]
pub fn outside_click(rects: &[(f32, f32, f32, f32)], shown: std::time::Instant) -> bool {
    mac::outside_click(rects, shown)
}
