//! 内置图片预览：独立浮层窗口，不受主面板大小限制。
//!
//! 顶部一行文件名 + 关闭按钮，下面整幅图按窗口内可用区域等比缩放显示。

use std::rc::Rc;

use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

use crate::icons::{self, Icon};
use crate::state::State;
use crate::theme;

pub const WIDTH: f32 = 720.0;
pub const HEIGHT: f32 = 560.0;
/// 图区的可用范围（窗口扣掉顶栏与内边距）
const VIEW_W: f32 = WIDTH - 32.0;
const VIEW_H: f32 = HEIGHT - 52.0;

pub fn content() -> impl IntoElement {
    let s = crate::state::state();
    let picture_state = s.clone();

    view()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .flex_col()
        .rounded(px(theme::RADIUS_PANEL))
        .border(px(1.0))
        .border_color(|| theme::line(true))
        .bg(|| theme::panel_bg(true))
        .window_drag(true)
        .child(title_bar(&s))
        .child(
            view()
                .flex_1()
                .flex_row()
                .items_center()
                .window_drag(false)
                .p(px(8.0))
                // 左右两侧上下居中的切换按钮：当前会话的图片循环查看
                .child(nav_button(&s, false))
                .child(
                    view()
                        .flex_1()
                        .h_full()
                        .items_center()
                        .justify_center()
                        .child(dynamic(move || picture(&picture_state))),
                )
                .child(nav_button(&s, true)),
        )
}

/// 左/右切换按钮：切到当前会话的上一张/下一张图片
fn nav_button(s: &Rc<State>, forward: bool) -> impl IntoElement {
    let state = s.clone();

    view()
        .flex_shrink_0()
        .w(px(30.0))
        .h(px(30.0))
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .on_press(move || state.image_view_step(forward))
        .child(icons::icon(
            if forward { Icon::Next } else { Icon::Prev },
            16.0,
            theme::muted(),
        ))
}

fn title_bar(s: &Rc<State>) -> impl IntoElement {
    let close = s.clone();
    let name_state = s.clone();

    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .child(dynamic(move || {
            let name = name_state
                .image_view
                .get()
                .and_then(|path| path.file_name().map(|name| name.to_string_lossy().to_string()))
                .unwrap_or_default();

            let t = raven_core::i18n::tr(name_state.lang.get());

            text(t.image_view_title.replace(
                "{}",
                &crate::panel::ellipsize_by(&name, 380.0),
            ))
                .flex_1()
                .truncate()
                .text_size(px(theme::FS_SMALL + 1.0))
                .text_color(|| theme::text_color(true))
        }))
        .child(
            // 标题栏整体是拖拽区，关闭按钮单独关掉 drag，否则点击被当作标题栏拖动吞掉
            view()
                .flex_shrink_0()
                .p(px(4.0))
                .rounded(px(6.0))
                .window_drag(false)
                .on_press(move || close.close_image_view())
                .child(icons::icon(Icon::Close, 14.0, theme::muted())),
        )
}

fn picture(s: &Rc<State>) -> AnyElement {
    let Some(path) = s.image_view.get() else {
        return view().into_element();
    };

    let Some(full) = s.preview_of(&path) else {
        return view()
            .py(px(theme::PAD))
            .child(
                text(raven_core::i18n::tr(s.lang.get()).image_broken)
                    .text_size(px(theme::FS_SMALL))
                    .text_color(|| theme::muted()),
            )
            .into_element();
    };

    // 等比缩放到窗口内可用区域
    let scale = (VIEW_W / full.width as f32)
        .min(VIEW_H / full.height as f32)
        .min(1.0);
    let w = (full.width as f32 * scale).max(1.0);
    let h = (full.height as f32 * scale).max(1.0);
    let rgba = full.rgba.clone();

    view()
        .rounded(px(8.0))
        .border(px(1.0))
        .border_color(|| theme::line(true))
        .child(
            image(ImageSrc::rgba(full.side_w, full.side_h, rgba))
                .w(px(w))
                .h(px(h)),
        )
        .into_element()
}
