//! 「会话」tab：按联系人聚合的会话列表，按最新一条消息的时间倒序。

use std::rc::Rc;

use raven_core::i18n::tr;
use nsh_core::prelude::*;

use crate::panel::{ago, ellipsize_by, ellipsize_row_name};
use crate::state::{ConvRow, State};
use crate::{theme, widgets};

pub fn content(s: &Rc<State>, dark: bool) -> AnyElement {
    let state = s.clone();

    scroll()
        .flex_1()
        .p(px(8.0))
        .child(dynamic(move || list(&state, dark)))
        .into_element()
}

fn list(s: &Rc<State>, dark: bool) -> AnyElement {
    let rows = s.conversations();
    let t = tr(s.lang.get());

    if rows.is_empty() {
        return view()
            .w_full()
            .py(px(theme::PAD))
            .child(
                text(t.empty_messages)
                    .text_size(px(theme::FS_SMALL))
                    .text_color(|| theme::muted()),
            )
            .into_element();
    }

    let mut column = view().flex_col().gap(px(6.0)).w_full();

    for row in rows {
        let open_state = s.clone();
        let id = row.id.clone();

        column = column.child(row_view(row, dark, s.lang.get(), move || {
            open_state.open_chat(&id)
        }));
    }

    column.into_element()
}

/// 一条会话：头像 + 昵称 + 摘要，右侧时间与未读红点
fn row_view(
    row: ConvRow,
    dark: bool,
    lang: raven_core::i18n::Lang,
    on_open: impl Fn() + 'static,
) -> AnyElement {
    let name = row.name.clone();
    let preview = ellipsize_by(&row.preview, 124.0);
    let time = ago(row.at, lang);
    let unread = row.unread;
    let online = row.online;

    // 右侧一列：时间在上，有未读才显示红点
    let mut side = view().flex_col().flex_shrink_0().items_end().gap(px(4.0)).child(
        text(time)
            .text_size(px(theme::FS_SMALL - 1.0))
            .text_color(|| theme::muted()),
    );

    if unread > 0 {
        side = side.child(unread_badge(unread));
    }

    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(theme::RADIUS_ITEM))
        .bg(move || theme::surface(dark))
        .border(px(1.0))
        .border_color(move || theme::line(dark))
        // 悬停：背景与描边各亮一档
        .hover(move |style| {
            style
                .bg(theme::surface_hover(dark))
                .border_color(theme::line_hover(dark))
        })
        .on_press(move || on_open())
        .child(widgets::avatar(
            name.clone(),
            row.avatar,
            36.0,
            row.online,
            dark,
            Some(row.platform.kind()),
        ))
        .child(
            view()
                .flex_col()
                .flex_1()
                .gap(px(2.0))
                .child(
                    text(ellipsize_row_name(&name))
                        .truncate()
                        .line_height(px(16.0))
                        .text_size(px(theme::FS_SMALL))
                        .text_color(move || {
                            if online {
                                theme::text_color(dark)
                            } else {
                                theme::muted()
                            }
                        }),
                )
                .child(
                    text(preview)
                        .truncate()
                        .line_height(px(15.0))
                        .text_size(px(theme::FS_SMALL - 1.0))
                        .text_color(|| theme::muted()),
                ),
        )
        .child(side.into_element())
        .into_element()
}

/// 未读红点：红底白字角标，超过 99 显示「99+」
fn unread_badge(count: u32) -> AnyElement {
    let label = if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    };

    view()
        .min_w(px(17.0))
        .h(px(16.0))
        .px(px(5.0))
        .rounded(px(8.0))
        .items_center()
        .justify_center()
        .bg(|| theme::danger())
        .child(
            text(label)
                .text_size(px(10.0))
                .text_color(|| theme::white()),
        )
        .into_element()
}
