//! 托盘弹出的玻璃面板：消息、联系人、扫码、设置。

mod contacts;
mod messages;

use std::rc::Rc;

use raven_core::i18n::{Lang, Tr, tr};
use nsh_core::element::ImageSrc;
use nsh_core::element::desktop::{popup_menu_at, MenuItem};
use nsh_core::element::input;
use nsh_core::prelude::*;

use crate::icons::{self, Icon};
use crate::pet::Skin;
use crate::state::{self, LineStatus, Page, State, Tab};
use crate::theme;
use crate::widgets;
pub const WIDTH: f32 = 300.0;
/// 原「标题行 + 页签行」合并成一行后，省出的高度全部让给消息/联系人列表
pub const HEIGHT: f32 = 412.0;
/// 文件接收提示窗
pub const OFFER_WIDTH: f32 = 320.0;
pub const OFFER_HEIGHT: f32 = 240.0;

/// 右上角的文件接收提示：每条待确认的文件都能「接收 / 拒绝」
pub fn offer_content() -> impl IntoElement {
    let s = state::state();
    let list_state = s.clone();
    let dark = s.dark.get();
    let t = tr(s.lang.get());

    view()
        .w(px(OFFER_WIDTH))
        .h(px(OFFER_HEIGHT))
        .flex_col()
        .gap(px(theme::GAP))
        .p(px(theme::PAD))
        .rounded(px(theme::RADIUS_PANEL))
        .border(px(1.0))
        .border_color(move || theme::line(dark))
        .bg(move || theme::panel_bg(dark))
        .window_drag(true)
        .child(
            text(t.file_offer_title)
                .text_size(px(theme::FS_SMALL + 1.0))
                .text_color(move || theme::text_color(dark)),
        )
        .child(
            scroll()
                .flex_1()
                .window_drag(false)
                .child(dynamic(move || offer_list(&list_state))),
        )
}

fn offer_list(s: &Rc<State>) -> AnyElement {
    let items = s.pending.get();
    let t = tr(s.lang.get());
    let dark = s.dark.get();

    if items.is_empty() {
        return view().into_element();
    }

    let mut column = view().flex_col().gap(px(6.0)).w_full();

    for offer in &items {
        let accept_state = s.clone();
        let reject_state = s.clone();
        let accept_id = offer.id.clone();
        let reject_id = offer.id.clone();

        column = column.child(
            view()
                .flex_col()
                .gap(px(6.0))
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(theme::RADIUS_ITEM))
                .bg(move || theme::surface(dark))
                .border(px(1.0))
                .border_color(move || theme::line(dark))
                .child(
                    text(t.file_offer.replace("{}", &offer.from))
                        .w_full()
                        .truncate()
                        .text_size(px(theme::FS_SMALL))
                        .text_color(|| theme::muted()),
                )
                .child(
                    text(ellipsize_by(&offer.name, 236.0))
                        .w_full()
                        .truncate()
                        .text_size(px(theme::FS_SMALL + 1.0))
                        .text_color(move || theme::text_color(dark)),
                )
                .child(
                    text(size_label(offer.size))
                        .text_size(px(theme::FS_SMALL - 1.0))
                        .text_color(|| theme::muted()),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(6.0))
                        .w_full()
                        .window_drag(false)
                        .child(offer_button(t.action_accept, true, dark, move || {
                            accept_state.accept_offer(&accept_id)
                        }))
                        .child(offer_button(t.action_reject, false, dark, move || {
                            reject_state.reject_offer(&reject_id)
                        })),
                ),
        );
    }

    column.into_element()
}

fn offer_button(
    label: &'static str,
    primary: bool,
    dark: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex_1()
        .items_center()
        .py(px(5.0))
        .rounded(px(999.0))
        .bg(move || {
            if primary {
                theme::brand()
            } else {
                theme::surface(dark)
            }
        })
        .border(px(1.0))
        .border_color(move || {
            if primary {
                theme::clear()
            } else {
                theme::line(dark)
            }
        })
        .child(
            text(label)
                .text_size(px(theme::FS_SMALL))
                .text_color(move || {
                    if primary {
                        theme::white()
                    } else {
                        theme::muted()
                    }
                }),
        )
        .on_press(move || on_press())
}

/// 「1.2 MB」这样的文件大小；未知（0）返回空串
fn size_label(bytes: u64) -> String {
    const KB: f64 = 1024.0;

    if bytes == 0 {
        return String::new();
    }

    let size = bytes as f64;

    if size < KB {
        format!("{bytes} B")
    } else if size < KB * KB {
        format!("{:.1} KB", size / KB)
    } else if size < KB * KB * KB {
        format!("{:.1} MB", size / (KB * KB))
    } else {
        format!("{:.1} GB", size / (KB * KB * KB))
    }
}

/// 面板内容。
///
/// NSH 的组件只渲染一次（reactive-components.md），所以动态部分必须用
/// [`dynamic`] / [`when`] 绑定到信号；否则点了页签界面不会变。
pub fn content() -> impl IntoElement {
    let s = state::state();
    let line_state = s.clone();
    let bg_state = s.clone();
    let head_state = s.clone();

    view()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .flex_col()
        .gap(px(theme::GAP))
        .p(px(theme::PAD))
        .rounded(px(theme::RADIUS_PANEL))
        .border(px(1.0))
        .border_color(move || theme::line(line_state.dark.get()))
        .bg(move || theme::panel_bg(bg_state.dark.get()))
        .child(dynamic(move || header(head_state.clone())))
        .child(dynamic(move || body(s.clone())))
}

fn body(s: Rc<State>) -> impl IntoElement {
    let page = s.page.get();
    let t = tr(s.lang.get());
    let dark = s.dark.get();

    match page {
        Page::People => people(s, t, dark).into_element(),
        Page::Qr => qr(dark).into_element(),
        Page::Setup => setup(s, t, dark).into_element(),
        Page::Profile => profile(s, dark).into_element(),
        Page::Chat => chat(s, t, dark).into_element(),
        Page::Lang => lang_page(s, dark).into_element(),
        Page::Ttl => ttl_page(s, dark).into_element(),
        Page::Subnets => subnets_page(s, dark).into_element(),
    }
}

/// 顶部单行：应用名 + 组合页签（消息|联系人）+ 二维码/设置。
///
/// 应用名只做纯文本不加样式；页签是一个连体分段控件；
/// 二维码、设置顺延在同一行右端。
fn header(s: Rc<State>) -> impl IntoElement {
    let t = tr(s.lang.get());
    let dark = s.dark.get();
    let tab = s.tab.get();
    let scan = s.clone();
    let setup = s.clone();
    let pin_state = s.clone();
    let pin_signal = s.pinned.clone();
    let pin_toggle = s.clone();
    let profile = s.clone();
    let avatar_state = s.clone();
    let messages_state = s.clone();
    let contacts_state = s.clone();

    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        // 面板钉在托盘处，不允许拖动
        .window_drag(false)
        // 我的头像：点开我的名片页（应用名不在主界面常驻）
        .child(
            view()
                .on_press(move || profile.page.set(Page::Profile))
                .child(dynamic(move || {
                    // 必须 tracked 读取：选完头像这里要立即跟着变
                    widgets::avatar(
                        avatar_state.name.get(),
                        avatar_state.avatar.get(),
                        26.0,
                        true,
                        dark,
                        None,
                    )
                })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .p(px(2.0))
                .rounded(px(999.0))
                .bg(move || theme::surface(dark))
                .border(px(1.0))
                .border_color(move || theme::line(dark))
                .child(tab_seg(
                    messages_state,
                    t.tab_messages,
                    tab == Tab::Messages,
                    Tab::Messages,
                ))
                .child(tab_seg(
                    contacts_state,
                    t.tab_contacts,
                    tab == Tab::Contacts,
                    Tab::Contacts,
                )),
        )
        // 中段弹性撑开：二维码、设置贴右缘
        .child(view().flex_1())
        // 钉住面板：开着不随失焦收起；钉住时图钉亮品牌色
        .child(
            dynamic(move || {
                let pinned = pin_state.pinned.get();
                let color = if pinned {
                    theme::brand()
                } else {
                    theme::muted()
                };

                // 在 dynamic 闭包体内克隆：外层 Fn 闭包不能把捕获变量 move 进内层闭包
                let pin_read = pin_signal.clone();
                let pin_click = pin_toggle.clone();

                view()
                    .p(px(2.0))
                    .rounded(px(7.0))
                    .window_drag(false)
                    .on_press(move || pin_click.set_pinned(!pin_read.get_untracked()))
                    .child(icons::icon(Icon::Pin, 18.0, color))
            }),
        )
        .child(
            view()
                .p(px(2.0))
                .rounded(px(7.0))
                .window_drag(false)
                .on_press(move || scan.page.set(Page::Qr))
                .child(icons::icon(Icon::Qr, 18.0, theme::muted())),
        )
        .child(
            view()
                .p(px(2.0))
                .rounded(px(7.0))
                .window_drag(false)
                .on_press(move || setup.toggle_setup())
                .child(icons::icon(Icon::Settings, 18.0, theme::muted())),
        )
}

/// 组合页签里的单个分段：选中时品牌实底，未选中透明
fn tab_seg(s: Rc<State>, label: &'static str, active: bool, tab: Tab) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .px(px(9.0))
        .py(px(4.0))
        .rounded(px(999.0))
        .bg(move || {
            if active {
                theme::brand()
            } else {
                theme::clear()
            }
        })
        .window_drag(false)
        .on_press(move || {
            s.page.set(Page::People);
            s.tab.set(tab);
        })
        .child(
            text(label).text_size(px(theme::FS_SMALL)).text_color(move || {
                if active {
                    theme::white()
                } else {
                    theme::muted()
                }
            }),
        )
}

/// 消息 / 联系人共用一个面板体，切换只换这里。
fn people(s: Rc<State>, t: &'static Tr, dark: bool) -> AnyElement {
    match s.tab.get() {
        Tab::Messages => messages::content(&s, dark),
        Tab::Contacts => contacts::content(&s, t, dark),
    }
}

/// 「刚刚 / N 分钟前 / N 小时前」
pub(crate) fn ago(at: std::time::Instant, lang: Lang) -> String {
    let t = tr(lang);

    match at.elapsed().as_secs() {
        0..=59 => t.time_just_now.to_owned(),
        60..=3599 => t
            .time_minutes_ago
            .replace("{}", &(at.elapsed().as_secs() / 60).to_string()),
        secs => t
            .time_hours_ago
            .replace("{}", &(secs / 3600).to_string()),
    }
}

/// 和某个联系人的会话页：发文字、发文件、收藏
fn chat(s: Rc<State>, t: &'static Tr, dark: bool) -> impl IntoElement {
    let peer = s.active_peer();
    let name = peer
        .as_ref()
        .map(|peer| peer.name.clone())
        .unwrap_or_default();
    let online = peer.as_ref().map(|peer| peer.online).unwrap_or(false);
    let peer_id = peer
        .as_ref()
        .map(|peer| peer.id.clone())
        .unwrap_or_default();
    let favorite = s.is_favorite(&peer_id);
    let ttl_on = s.ttl_minutes(&peer_id) > 0;

    let back_state = s.clone();
    let fav_state = s.clone();
    let ttl_state = s.clone();
    let fav_id = peer_id;
    let fav_name = name.clone();
    let tools_state = s.clone();
    let send_state = s.clone();
    let input_state = s.clone();
    let reply_state = s.clone();
    let notice_state = s.clone();
    let list_state = s.clone();
    let drop_state = s.clone();
    let qr_state = s.clone();
    let scroll_ref = nsh_core::element::element_ref();
    s.register_chat_scroll(scroll_ref.clone());

    view()
        .flex_col()
        .gap(px(8.0))
        .flex_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .window_drag(false)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(3.0))
                        .child(icons::icon(Icon::Back, 14.0, theme::muted()))
                        .child(
                            text(t.action_back)
                                .text_size(px(theme::FS_SMALL))
                                .text_color(|| theme::muted()),
                        )
                        .on_press(move || back_state.close_chat()),
                )
                .child(widgets::avatar(
                    name.clone(),
                    peer
                        .as_ref()
                        .map(|peer| peer.avatar)
                        .unwrap_or_default(),
                    26.0,
                    online,
                    dark,
                    Some(
                        peer.as_ref()
                            .map(|peer| peer.platform.kind())
                            .unwrap_or(crate::model::DeviceKind::Pc),
                    ),
                ))
                .child(
                    text(ellipsize_by(&name, 110.0))
                        .flex_1()
                        .truncate()
                        .text_size(px(theme::FS_SMALL + 1.0))
                        .text_color(move || theme::text_color(dark)),
                )
                // 收藏：只留一枚星形
                .child(
                    view()
                        .p(px(4.0))
                        .child(icons::icon(
                            if favorite { Icon::StarOn } else { Icon::Star },
                            18.0,
                            if favorite {
                                theme::brand()
                            } else {
                                theme::muted()
                            },
                        ))
                        .on_press(move || fav_state.toggle_favorite(&fav_id, &fav_name)),
                )
                // 阅后即焚时效：开启时时钟点亮品牌色，点开独立时效页
                .child(
                    view()
                        .p(px(4.0))
                        .child(icons::icon(
                            Icon::Clock,
                            18.0,
                            if ttl_on {
                                theme::brand()
                            } else {
                                theme::muted()
                            },
                        ))
                        .on_press(move || ttl_state.page.set(Page::Ttl)),
                ),
        )
        .child(
            scroll()
                .flex_1()
                .rounded(px(theme::RADIUS_ITEM))
                .bg(move || theme::surface(dark))
                .border(px(1.0))
                .border_color(move || theme::line(dark))
                .p(px(8.0))
                .element_ref(&scroll_ref)
                .child(dynamic(move || chat_messages(&list_state, dark))),
        )
        .child(
            view()
                .flex_col()
                .window_drag(false)
                .child(notice_bar(&notice_state))
                .child(reply_bar(&reply_state, dark))
                .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                // 聊天工具入口：点加号展开，截图/发文件等都收在这里
                .child(
                    view()
                        .w(px(36.0))
                        .h(px(36.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .border(px(1.0))
                        .border_color(move || theme::line(dark))
                        .child(icons::icon(Icon::Plus, 18.0, theme::muted()))
                        .on_press(move |event: &PressEvent| {
                            let menu_state = tools_state.clone();
                            let mut items = Vec::new();

                            // 桌面三端与鸿蒙都有系统截图入口；网页版没有
                            #[cfg(any(
                                target_os = "windows",
                                target_os = "macos",
                                all(target_os = "linux", not(target_env = "ohos")),
                                target_env = "ohos"
                            ))]
                            items.push(
                                MenuItem::new(t.action_screenshot)
                                    .icon(icons::source(
                                        Icon::Screenshot,
                                        16.0,
                                        theme::muted(),
                                    ))
                                    .on_select(|| crate::platform::screenshot::take_screenshot()),
                            );

                            items.push(
                                MenuItem::new(t.action_send_file)
                                    .icon(icons::source(Icon::SendFile, 16.0, theme::muted()))
                                    .on_select(move || menu_state.send_file()),
                            );

                            let _ = popup_menu_at(items, event.page_position);
                        }),
                )
                .child({
                    let rebuild = input_state;

                    // NSH 的 default_value 只在节点首次挂载时生效：发送后把
                    // 输入框换一种嵌套结构，强制重挂载才会真正清空；
                    // 逐字输入不动 clear_tick，不重建、不打断输入法
                    dynamic(move || {
                        // 读 clear_tick 建立订阅：发送后触发本 dynamic 重建
                        let _tick = rebuild.clear_tick.get();
                        let state = rebuild.clone();
                        let submit = rebuild.clone();
                        let paste = rebuild.clone();
                        // 待发图片变化也重建：粘贴块跟随更新（field 节点复用，文字不丢）
                        let images = rebuild.pending_images.get();

                        // 高度按「行数 × 行高」精确控制：实测 13px 字体行高约 17px，
                        // 3 行 = 51，加 py(3×2) 与边框(1×2) ≈ 59。
                        // 之前 76/70 都按 21px 行高估大了，外框看着像 3.7 行。
                        let field = input()
                            .flex_1()
                            .min_h(px(30.0))
                            .max_h(px(59.0))
                            .multiline(true)
                            .submit_behavior(SubmitBehavior::Submit)
                            .placeholder(t.chat_placeholder)
                            .px(px(8.0))
                            .py(px(3.0))
                            .text_size(px(theme::FS_SMALL + 1.0))
                            .text_color(move || theme::text_color(dark))
                            .default_value(rebuild.draft_text())
                            .on_change(move |value: &str| state.set_draft(value.to_owned()))
                            .on_submit(move |_: &str| submit.send_draft())
                            // 图片粘贴进待发区（文字仍按默认行为插入输入框）
                            .on_paste(move |event: &nsh_core::PasteEvent| {
                                if !event.too_large.is_empty() {
                                    paste.set_notice(t.notice_image_too_big);
                                }

                                paste.add_pasted_images(
                                    event.files.clone(),
                                    event.uris.clone(),
                                );
                            });

                        // 待发引用图占输入框上部一行（迷你缩略图 + 右上角 x），文字从下一行开始
                        let mut chips = view()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(8.0))
                            .px(px(8.0))
                            .pt(px(6.0));

                        if !images.is_empty() {
                            for (index, pending) in images.iter().enumerate() {
                                let remove = rebuild.clone();
                                let thumb = pending.thumb.clone();
                                let longest = (thumb.width.max(thumb.height) as f32).max(1.0);
                                let scale = 36.0 / longest;
                                let (w, h) = (
                                    (thumb.width as f32 * scale).max(1.0),
                                    (thumb.height as f32 * scale).max(1.0),
                                );
                                let src =
                                    ImageSrc::rgba(thumb.side_w, thumb.side_h, thumb.rgba.clone());
                                // 红色圆形 x 固定在缩略图右上角，压出一半角
                                let badge = 13.0;

                                chips = chips.child(
                                    view()
                                        .relative()
                                        .w(px(w))
                                        .h(px(h))
                                        .mt(px(4.0))
                                        .child(
                                            view()
                                                .w(px(w))
                                                .h(px(h))
                                                .rounded(px(6.0))
                                                .border(px(1.0))
                                                .border_color(move || theme::line(dark))
                                                .child(image(src).w(px(w)).h(px(h))),
                                        )
                                        .child(
                                            view()
                                                .absolute()
                                                .w(px(badge))
                                                .h(px(badge))
                                                .rounded(px(badge / 2.0))
                                                .items_center()
                                                .justify_center()
                                                .bg(move || theme::danger())
                                                .border(px(1.0))
                                                .border_color(move || theme::panel_bg(dark))
                                                .translate_x(px(w - badge - 2.0))
                                                .translate_y(px(2.0))
                                                .on_press(move || {
                                                    remove.remove_pending_image(index)
                                                })
                                                .child(
                                                    text("x")
                                                        .text_size(px(8.0))
                                                        .text_color(|| theme::white()),
                                                ),
                                        ),
                                );
                            }
                        }

                        // NSH 的 default_value 只在节点首次挂载时生效：发送后把
                        // 输入框换一种嵌套结构，强制重挂载才会真正清空；
                        // 逐字输入不动 clear_tick，不重建、不打断输入法
                        let box_bg = move || theme::panel_bg(dark);
                        let box_line = move || theme::line(dark);

                        if rebuild.rebuild_key.get() % 2 == 0 {
                            view()
                                .flex_1()
                                .flex_col()
                                .rounded(px(10.0))
                                .bg(box_bg)
                                .border(px(1.0))
                                .border_color(box_line)
                                .child(chips)
                                .child(view().flex_row().child(field))
                                .into_element()
                        } else {
                            view()
                                .flex_1()
                                .flex_col()
                                .rounded(px(10.0))
                                .bg(box_bg)
                                .border(px(1.0))
                                .border_color(box_line)
                                .child(chips)
                                .child(view().child(view().flex_row().child(field)))
                                .into_element()
                        }
                    })
                })
                .child(
                    view()
                        .h(px(36.0))
                        .flex_shrink_0()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .px(px(13.0))
                        .rounded(px(10.0))
                        .bg(|| theme::brand())
                        .on_press(move || send_state.send_draft())
                        .child(icons::icon(Icon::Send, 14.0, theme::white()))
                        .child(
                            text(t.action_send)
                                .text_size(px(theme::FS_SMALL))
                                .text_color(|| theme::white()),
                        ),
                ),
            ),
        )
        // 文件拖进会话窗口松手，立即发给当前联系人
        .on_file_drop(move |event: &FileDropEvent| {
            drop_state.drop_files_on_chat(event.uris.clone());
        })
        // 右键「URL 转二维码」的浮窗：叠在会话页上，锚在那条消息旁
        .child(dynamic(move || url_qr_popover(&qr_state)))
}

/// 浮窗里二维码的边长（逻辑点）
const URL_QR_SIDE: f32 = 160.0;

/// URL 转二维码的浮窗：贴在消息行旁，点浮窗外或按 Esc 收起
fn url_qr_popover(s: &Rc<State>) -> AnyElement {
    let Some(popup) = s.url_qr.get() else {
        return view().into_element();
    };
    let t = tr(s.lang.get());
    let dark = s.dark.get();
    let outside = s.clone();
    let cancel = s.clone();

    let mut card = view()
        .window_drag(false)
        .flex_col()
        .items_center()
        .gap(px(6.0))
        .p(px(10.0))
        .rounded(px(theme::RADIUS_ITEM))
        .border(px(1.0))
        .border_color(move || theme::line_hover(dark))
        .bg(move || theme::panel_bg(dark))
        .child(
            text(t.action_url_qr)
                .text_size(px(theme::FS_SMALL))
                .text_color(|| theme::muted()),
        );

    card = match crate::qr::image_source(&popup.url, URL_QR_SIDE) {
        Some(source) => card.child(
            view()
                .p(px(6.0))
                .rounded(px(6.0))
                .bg(|| theme::white())
                .child(image(source).w(px(URL_QR_SIDE)).h(px(URL_QR_SIDE))),
        ),
        None => card.child(
            text(t.qr_failed)
                .text_size(px(theme::FS_SMALL))
                .text_color(|| theme::muted()),
        ),
    };

    card = card.child(
        text(ellipsize_by(&popup.url, URL_QR_SIDE))
            .text_size(px(theme::FS_SMALL - 1.0))
            .text_color(|| theme::muted()),
    );

    overlay()
        .anchor(&popup.anchor)
        .placement(Placement::Bottom)
        .align(Align::Center)
        .offset(px(6.0))
        .on_press_outside(move |_: &Point<Points>| outside.close_url_qr())
        .on_cancel(move || cancel.close_url_qr())
        .child(card)
        .into_element()
}

/// 输入区上方的一次性提示条（图片超限等），几秒后自动消失
fn notice_bar(s: &Rc<State>) -> AnyElement {
    let state = s.clone();

    dynamic(move || {
        let Some(message) = state.notice.get() else {
            return view().h(px(0.0)).into_element();
        };

        view()
            .flex_row()
            .items_center()
            .w_full()
            .px(px(8.0))
            .py(px(4.0))
            .mb(px(6.0))
            .rounded(px(8.0))
            .bg(move || theme::danger().alpha(0.14))
            .border(px(1.0))
            .border_color(move || theme::danger().alpha(0.5))
            .child(
                text(message)
                    .flex_1()
                    .truncate()
                    .text_size(px(theme::FS_SMALL - 1.0))
                    .text_color(move || theme::danger()),
            )
            .into_element()
    })
}

/// 输入框顶部的回复条：缩略引用 + 关闭
fn reply_bar(s: &Rc<State>, dark: bool) -> AnyElement {
    let state = s.clone();

    dynamic(move || {
        let Some(reply) = state.reply.get() else {
            return view().h(px(0.0)).into_element();
        };

        let close = state.clone();
        let t = tr(state.lang.get());

        view()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .px(px(8.0))
            .py(px(4.0))
            .mb(px(6.0))
            .rounded(px(8.0))
            .bg(move || theme::surface(dark))
            .border(px(1.0))
            .border_color(move || theme::line(dark))
            .child(
                text(t.reply_prefix.replace("{}", &one_line(&reply.text)))
                    .flex_1()
                    .truncate()
                    .text_size(px(theme::FS_SMALL - 1.0))
                    .text_color(|| theme::muted()),
            )
            .child(
                view()
                    .flex_shrink_0()
                    .p(px(2.0))
                    .rounded(px(5.0))
                    .on_press(move || close.clear_reply())
                    .child(icons::icon(Icon::Close, 11.0, theme::muted())),
            )
            .into_element()
    })
}

/// 气泡最大宽度：面板内容约 254，气泡占 186（约 73%），加上头像也 < 90%
const BUBBLE_MAX: f32 = 186.0;
/// 会话文字的最大宽度（气泡左右各 10 的内边距）
const TEXT_MAX: f32 = BUBBLE_MAX - 20.0;

/// 会话记录
fn chat_messages(s: &Rc<State>, dark: bool) -> AnyElement {
    let lines = s.lines.get();
    s.clear_line_refs();
    s.sync_chat_scroll(lines.len());

    if lines.is_empty() {
        return view()
            .w_full()
            .py(px(theme::PAD))
            .child(
                text(tr(s.lang.get()).empty_chat)
                    .text_size(px(theme::FS_SMALL))
                    .text_color(|| theme::muted()),
            )
            .into_element();
    }

    // 微信式排版：收左发右、两侧头像、间隔超 5 分钟居中显示时间
    let peer = s.active_peer();
    let peer_name = peer
        .as_ref()
        .map(|peer| peer.name.clone())
        .unwrap_or_default();
    let peer_online = peer.as_ref().map(|peer| peer.online).unwrap_or(false);
    let self_name = s.name.get_untracked();
    let self_avatar = s.avatar.get_untracked();
    let peer_avatar = peer.as_ref().map(|peer| peer.avatar).unwrap_or(0);

    let mut column = view().flex_col().gap(px(10.0)).w_full();
    let mut prev: Option<std::time::Instant> = None;

    for line in &lines {
        let show_time = prev.map_or(true, |at| {
            line.at.saturating_duration_since(at).as_secs() > 300
        });
        prev = Some(line.at);

        if show_time {
            column = column.child(
                view().w_full().items_center().child(
                    text(ago(line.at, s.lang.get()))
                        .text_size(px(theme::FS_SMALL - 2.0))
                        .text_color(|| theme::muted()),
                ),
            );
        }

        // 撤回后的消息：气泡整行换成灰色提示；文本消息还能点「重新编辑」回填
        if line.recalled {
            let editable =
                line.outgoing && line.file.is_none() && line.img.is_none() && !line.text.is_empty();
            column = column.child(recalled_row(
                s,
                line.id,
                line.outgoing,
                editable,
                &peer_name,
            ));
            continue;
        }

        // 对方明确拒收的文件：不显示正常消息，换成一行灰色系统提示
        if line.status == LineStatus::Rejected {
            let name = line
                .file
                .as_ref()
                .map(|(name, _)| name.clone())
                .filter(|name| !name.is_empty())
                .or_else(|| {
                    line.img.as_ref().and_then(|path| {
                        path.file_name().map(|name| name.to_string_lossy().to_string())
                    })
                })
                .unwrap_or_else(|| line.text.clone());

            let hint = tr(s.lang.get()).file_rejected.replace("{}", &name);
            column = column.child(system_row(hint));
            continue;
        }

        let body = line.text.clone();
        let outgoing = line.outgoing;
        let status = line.status;
        let file_name = line.file.as_ref().map(|(name, _)| name.clone());
        let img_path = line.img.clone();
        let line_id = line.id;

        // 图片消息：等比缩略图（低像素/高像素两档显示大小），双击开内置预览；
        // 文件消息：附件图标 + 文件名（单行省略），双击用系统默认程序打开；
        // 文字消息：给定确定宽度，长消息才会折行而不是横向溢出
        let (inner, content_width): (AnyElement, f32) = if let Some(path) = img_path {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();

            match s.thumb_of(&path) {
                Some(thumb) => {
                    let (w, h) = image_display_size(thumb.width, thumb.height);
                    let src = ImageSrc::rgba(thumb.side_w, thumb.side_h, thumb.rgba.clone());

                    (
                        view()
                            .rounded(px(6.0))
                            .border(px(1.0))
                            .border_color(move || theme::line(dark))
                            .child(image(src).w(px(w)).h(px(h)))
                            .into_element(),
                        w + 20.0,
                    )
                }
                // 解不开的图片（坏文件/老格式）：退回文件气泡样式
                None => (
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(view().flex_shrink_0().child(icons::icon(
                            Icon::File,
                            15.0,
                            theme::muted(),
                        )))
                        .child(
                            text(name)
                                .max_w(px(120.0))
                                .text_size(px(theme::FS_SMALL + 1.0))
                                .text_color(move || theme::text_color(dark)),
                        )
                        .into_element(),
                    141.0,
                ),
            }
        } else if let Some(name) = file_name {
            (
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(view().flex_shrink_0().child(icons::icon(
                        Icon::File,
                        15.0,
                        theme::muted(),
                    )))
                    .child(
                        text(name)
                            .max_w(px(120.0))
                            .text_size(px(theme::FS_SMALL + 1.0))
                            .text_color(move || theme::text_color(dark)),
                    )
                    .into_element(),
                141.0,
            )
        } else {
            let natural = estimate_width(&body);
            // 短消息按估宽收窄，长消息恰好卡在 TEXT_MAX，避免气泡被 max_w 裁掉
            let width = if natural > TEXT_MAX {
                TEXT_MAX
            } else {
                (natural + 2.0).max(24.0)
            };

            (
                message_text(&body, dark).w(px(width)).into_element(),
                width,
            )
        };

        // 引用回复：气泡顶部一条可点的缩略引用，点了滚回原消息
        let mut content = view().flex_col().gap(px(4.0));

        if let Some(reply) = &line.reply {
            let jump_state = s.clone();
            let target = reply.id;
            let quote_width = (content_width - 10.0).max(60.0);

            content = content.child(
                view()
                    .w(px(quote_width))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .bg(move || {
                        if outgoing {
                            theme::panel_bg(dark)
                        } else {
                            theme::surface(dark)
                        }
                    })
                    .border(px(1.0))
                    .border_color(|| theme::brand())
                    .on_press(move || jump_state.reveal_line(target))
                    .child(
                        text(one_line(&reply.text))
                            .w(px((quote_width - 12.0).max(40.0)))
                            .truncate()
                            .text_size(px(theme::FS_SMALL - 1.0))
                            .text_color(|| theme::muted()),
                    ),
            );
        }

        let inner = content.child(inner);

        // 右键菜单分组：第一组「复制 / 回复」，第二组「打开 / 在文件夹中显示」；
        // 同时登记行锚点供引用跳转
        let menu_state = s.clone();
        let menu_line = line.clone();
        let row_ref = nsh_core::element::element_ref();
        s.register_line_ref(line_id, row_ref.clone());

        // 第二组的文件操作目标：图片消息与文件消息都带落盘路径
        let file_target = line
            .img
            .clone()
            .or_else(|| line.file.as_ref().map(|(_, path)| path.clone()));

        let mut bubble = view()
            .max_w(px(BUBBLE_MAX))
            .px(px(10.0))
            .py(px(7.0))
            .rounded(px(10.0))
            .bg(move || {
                if outgoing {
                    theme::chat_out(dark)
                } else {
                    theme::panel_bg(dark)
                }
            })
            .border(px(1.0))
            .border_color(move || {
                if outgoing {
                    theme::clear()
                } else {
                    theme::line(dark)
                }
            })
            .child(inner);

        // 双击打开：图片消息开内置预览，文件消息用系统默认程序打开
        if let Some(target) = file_target.clone() {
            let open_state = s.clone();
            let open_target = target.clone();
            let is_image = line.img.is_some();

            bubble = bubble.on_press(move |event: &PressEvent| {
                if event.clicks == 2 {
                    if is_image {
                        open_state.open_image_view(&open_target);
                    } else {
                        open_state.open_line_file(&open_target);
                    }
                }
            });
        }

        let bubble = bubble
            .on_context_menu(move |event: &nsh_core::ContextMenuEvent| {
                let copy_state = menu_state.clone();
                let copy_text = menu_line.text.clone();
                let reply_state = menu_state.clone();
                let reply_line = menu_line.clone();
                let t = tr(menu_state.lang.get());

                let mut items = Vec::new();

                // 第一组：复制（文字/图片/文件路径）/ 二维码（有链接才有）/ 回复
                if !menu_line.text.is_empty() {
                    items.push(
                        MenuItem::new(t.action_copy).on_select(move || copy_state.copy_text(&copy_text)),
                    );
                }

                // 图片消息：复制位图到系统剪贴板，本应用输入框和其它应用都能粘贴。
                // 自己发的和别人发的图片都按同一份落盘路径处理，能力一致。
                if let Some(img_path) = menu_line.img.clone() {
                    let img_state = menu_state.clone();
                    items.push(MenuItem::new(t.action_copy_image).on_select(move || {
                        img_state.copy_image(&img_path);
                    }));
                }

                // 文件消息：复制文件落盘后的绝对路径，方便粘到别处打开
                if menu_line.img.is_none() {
                    if let Some((_, path)) = menu_line.file.as_ref() {
                        let path_state = menu_state.clone();
                        let path_value = path.clone();
                        items.push(MenuItem::new(t.action_copy_path).on_select(move || {
                            path_state.copy_path(&path_value);
                        }));
                    }
                }

                // 选中文字里有链接就转它，没选中才看整条消息
                let selected = menu_state.selected_text();
                if let Some(url) = qr_url(&selected, &menu_line.text) {
                    let qr_state = menu_state.clone();
                    let qr_line = menu_line.id;
                    items.push(
                        MenuItem::new(t.action_url_qr)
                            .on_select(move || qr_state.show_url_qr(url.clone(), qr_line)),
                    );
                }

                items.push(
                    MenuItem::new(t.action_reply).on_select(move || reply_state.set_reply(&reply_line)),
                );

                // 删除：仅从本机记录删掉，删前弹系统确认框
                let delete_state = menu_state.clone();
                let delete_id = menu_line.id;
                items.push(MenuItem::new(t.action_delete).on_select(move || {
                    let answer = nsh_base::alert_dialog()
                        .title(t.delete_title)
                        .description(t.delete_description)
                        .cancel("cancel", t.action_cancel)
                        .destructive("delete", t.action_delete)
                        .show();
                    let state = delete_state.clone();

                    nsh_core::element::spawn(async move {
                        if answer
                            .await
                            .is_ok_and(|answer| answer.action.as_deref() == Some("delete"))
                        {
                            state.delete_line(delete_id);
                        }
                    });
                }));

                // 撤回：自己发的、还没撤回、且发出未超过 3 分钟才有这项
                if menu_line.outgoing
                    && !menu_line.recalled
                    && menu_line.at.elapsed() <= crate::state::RECALL_WINDOW
                {
                    let recall_state = menu_state.clone();
                    let recall_id = menu_line.id;
                    items.push(
                        MenuItem::new(t.action_recall)
                            .on_select(move || recall_state.recall_line(recall_id)),
                    );
                }

                // 第二组：文件操作（有落盘路径才出现）
                if let Some(path) = &file_target {
                    let open_state = menu_state.clone();
                    let open_path = path.clone();
                    let reveal_state = menu_state.clone();
                    let reveal_path = path.clone();

                    items.push(MenuItem::separator());
                    items.push(
                        MenuItem::new(t.action_open).on_select(move || open_state.open_line_file(&open_path)),
                    );
                    items.push(MenuItem::new(reveal_label(menu_state.lang.get())).on_select(move || {
                        reveal_state.reveal_line_file(&reveal_path)
                    }));
                }

                let _ = popup_menu_at(items, event.page_position);
            });

        // 发送状态放到气泡外侧，避免挤占气泡宽度
        let status_el = if outgoing {
            let retry_state = s.clone();

            Some(match status {
                LineStatus::Sending => view()
                    .child(icons::icon(Icon::Clock, 12.0, theme::muted()))
                    .into_element(),
                LineStatus::Sent => view()
                    .child(icons::icon(Icon::Sent, 13.0, theme::success()))
                    .into_element(),
                LineStatus::Failed => view()
                    .on_press(move || retry_state.retry_line(line_id))
                    .child(icons::icon(Icon::Retry, 14.0, theme::danger()))
                    .into_element(),
                // 拒收的行已经在上面换成系统提示，不会再走到这里
                LineStatus::Rejected => view().into_element(),
            })
        } else {
            None
        };

        let avatar = if outgoing {
            widgets::avatar(self_name.clone(), self_avatar, 30.0, true, dark, None)
        } else {
            widgets::avatar(peer_name.clone(), peer_avatar, 30.0, peer_online, dark, None)
        };

        let row = if outgoing {
            let mut row = view()
                .flex_row()
                .items_start()
                .justify_end()
                .gap(px(8.0))
                .w_full();

            if let Some(status_el) = status_el {
                row = row.child(status_el);
            }

            row.child(bubble).child(avatar)
        } else {
            view()
                .flex_row()
                .items_start()
                .gap(px(8.0))
                .w_full()
                .child(avatar)
                .child(bubble)
        };

        column = column.child(row.element_ref(&row_ref));
    }

    // 整列一起可选：跨消息拖选；右键菜单由气泡自己接管，不再弹系统菜单
    let select_state = s.clone();

    column = column
        .selectable(true)
        .on_text_selection_change(move |event: &TextSelectionEvent| {
            select_state.set_selection(event.text.clone());
        });

    column.into_element()
}

/// 居中一行灰色系统提示（撤回、拒收这类非消息内容）
fn system_row(hint: String) -> AnyElement {
    view()
        .w_full()
        .flex_row()
        .justify_center()
        .items_center()
        .child(
            text(hint)
                .text_size(px(theme::FS_SMALL - 1.0))
                .text_color(|| theme::muted()),
        )
        .into_element()
}

/// 撤回后的占位行：居中一行灰色提示；
/// 自己发的文本消息额外带一个「重新编辑」文字按钮，点它把内容回填到输入框
fn recalled_row(
    s: &Rc<State>,
    line_id: u64,
    outgoing: bool,
    editable: bool,
    peer_name: &str,
) -> AnyElement {
    let t = tr(s.lang.get());
    let hint = if outgoing {
        t.recalled_self.to_owned()
    } else {
        let name = if peer_name.trim().is_empty() {
            t.fallback_peer
        } else {
            peer_name
        };

        t.recalled_peer.replace("{}", name)
    };

    let mut row = view()
        .w_full()
        .flex_row()
        .justify_center()
        .items_center()
        .gap(px(2.0))
        .child(
            text(hint)
                .text_size(px(theme::FS_SMALL - 1.0))
                .text_color(move || theme::muted()),
        );

    if editable {
        let reedit_state = s.clone();

        row = row
            .child(
                text(t.recalled_reedit_hint)
                    .text_size(px(theme::FS_SMALL - 1.0))
                    .text_color(move || theme::muted()),
            )
            .child(
                text(t.recalled_reedit)
                    .underline()
                    .text_size(px(theme::FS_SMALL - 1.0))
                    .text_color(move || theme::brand())
                    .on_press(move || reedit_state.reedit_line(line_id)),
            );
    }

    row.into_element()
}

/// 引用缩略文字压成一行
fn one_line(text: &str) -> String {
    text.lines().collect::<Vec<_>>().join(" ")
}

/// 「在文件夹中显示」在各平台的说法
fn reveal_label(lang: Lang) -> &'static str {
    let t = tr(lang);

    if cfg!(target_os = "macos") {
        t.reveal_finder
    } else {
        t.reveal_folder
    }
}

/// 缩略图的显示大小分档：
/// 低像素（最长边 ≤ 240）按 1:1 显示、封顶 120；高像素等比缩进 148 × 148
fn image_display_size(width: u32, height: u32) -> (f32, f32) {
    const SMALL_CAP: f32 = 120.0;
    const LARGE_BOX: f32 = 148.0;
    const PIXEL_TIER: f32 = 240.0;

    let (w, h) = (width as f32, height as f32);
    let longest = w.max(h).max(1.0);

    if longest <= PIXEL_TIER {
        let scale = longest.min(SMALL_CAP) / longest;
        ((w * scale).max(1.0), (h * scale).max(1.0))
    } else {
        let scale = LARGE_BOX / longest;
        (w * scale, h * scale)
    }
}

/// 粗略估宽：英文按 7px、其它按 12.5px（字号 13）
fn estimate_width(text: &str) -> f32 {
    text.lines()
        .map(|line| {
            line.chars()
                .map(|ch| if ch.is_ascii() { 7.0 } else { 12.5 })
                .sum::<f32>()
        })
        .fold(0.0, f32::max)
}

/// 消息文字里的一段：普通文本或链接
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Segment<'a> {
    Text(&'a str),
    Link(&'a str),
}

/// 找出下一段 http(s) 链接的字节范围
fn find_url(text: &str) -> Option<(usize, usize)> {
    let start = match (text.find("https://"), text.find("http://")) {
        (Some(a), Some(b)) => a.min(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };

    let mut end = start;

    for (offset, ch) in text[start..].char_indices() {
        if ch.is_whitespace() || "，。；：！？、）】》\"'<>".contains(ch) {
            break;
        }

        end = start + offset + ch.len_utf8();
    }

    // 去掉句尾的英文标点
    while end > start {
        let ch = text[start..end].chars().next_back()?;

        if ".,;:!?)]}'".contains(ch) {
            end -= ch.len_utf8();
        } else {
            break;
        }
    }

    (end > start + 7).then_some((start, end))
}

/// 右键时决定二维码指向哪个链接：
/// 有选中文字就只认选中片段，没选中才在整条消息里找
fn qr_url(selected: &str, whole: &str) -> Option<String> {
    let selected = selected.trim();
    let source = if selected.is_empty() { whole } else { selected };
    let (start, end) = find_url(source)?;

    Some(source[start..end].to_owned())
}

fn segments(text: &str) -> Vec<Segment<'_>> {
    let mut parts = Vec::new();
    let mut rest = text;

    while let Some((start, end)) = find_url(rest) {
        if start > 0 {
            parts.push(Segment::Text(&rest[..start]));
        }

        parts.push(Segment::Link(&rest[start..end]));
        rest = &rest[end..];
    }

    if !rest.is_empty() {
        parts.push(Segment::Text(rest));
    }

    parts
}

/// 把消息文字做成一个可折行的富文本块，链接是独立可点的文字段
fn message_text(body: &str, dark: bool) -> Text {
    let color = theme::text_color(dark);
    let size = px(theme::FS_SMALL + 1.0);
    let parts = segments(body);

    if parts.iter().all(|part| matches!(part, Segment::Text(_))) {
        return text(body.to_owned())
            .text_size(size)
            .text_color(move || color);
    }

    let mut block = text("").text_size(size).text_color(move || color);

    for part in parts {
        block = match part {
            Segment::Text(part) => block.child(
                text(part.to_owned())
                    .text_size(size)
                    .text_color(move || color),
            ),
            Segment::Link(url) => {
                let url = url.to_owned();

                block.child(
                    text(url.clone())
                        .text_size(size)
                        .text_color(|| theme::brand())
                        .on_press(move |event: &PressEvent| {
                            if link_modifier(event) {
                                let _ = open_url(url.clone());
                            }
                        }),
                )
            }
        };
    }

    block
}

/// Windows 用 Ctrl、macOS 用 Cmd
fn link_modifier(event: &PressEvent) -> bool {
    if cfg!(target_os = "macos") {
        event.modifiers.cmd
    } else {
        event.modifiers.ctrl
    }
}

pub(crate) fn ellipsize(name: &str) -> String {
    ellipsize_by(name, 66.0)
}

/// 同上，`budget` 是这一行能用的宽度（px，已扣掉省略号）
pub(crate) fn ellipsize_by(name: &str, budget: f32) -> String {
    let mut used = 0.0;
    let mut out = String::new();

    for ch in name.chars() {
        let width = char_width(ch);

        if used + width > budget {
            out.push('…');

            return out;
        }

        used += width;
        out.push(ch);
    }

    out
}

/// 列表行的名字省略：行内可用约 204（面板 300 − 滚动 p8×2 − 行 px6×2 −
/// 头像 28 − gap8），留余量取 192；字号 FS_SMALL(12) 的字宽比 13px 小一档
pub(crate) fn ellipsize_row_name(name: &str) -> String {
    let mut used = 0.0;
    let mut out = String::new();

    for ch in name.chars() {
        let width = if ch.is_ascii() { 5.7 } else { 10.2 };

        if used + width > 192.0 {
            out.push('…');

            return out;
        }

        used += width;
        out.push(ch);
    }

    out
}

/// 与 `ellipsize_by` 一致的字宽估算，供气泡宽度测试复用
#[cfg(test)]
pub(crate) fn text_width(text: &str) -> f32 {
    text.chars().map(char_width).sum()
}

fn char_width(ch: char) -> f32 {
    if ch.is_ascii() { 6.2 } else { 11.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names_are_untouched() {
        assert_eq!(ellipsize("书房台式"), "书房台式");
        assert_eq!(ellipsize(""), "");
    }

    #[test]
    fn long_cjk_names_get_an_ellipsis() {
        let cut = ellipsize("晓伟的 MacBook Pro");

        assert!(cut.ends_with('…'));
        // 至少比 NSH 按词断开（只有「晓伟的…」）露出更多
        assert!(cut.chars().count() > 4, "{cut}");
    }

    #[test]
    fn ascii_names_fit_more_characters() {
        let cut = ellipsize("office-desktop-01");

        assert!(cut.chars().count() > 8, "{cut}");
    }

    #[test]
    fn row_names_use_the_whole_line_before_ellipsis() {
        // 列表行可用约 204px：13 个字符的常见设备名必须完整显示
        let medium = "晓伟的 MacBook Pro";
        assert_eq!(ellipsize_row_name(medium), medium);

        // 25 个中文（约 255px）超过预算才截断
        let long = "一二三四五六七八九十一二三四五六七八九十一二三四五";
        let cut = ellipsize_row_name(long);
        assert!(cut.ends_with('…'), "{cut}");
        assert!(cut.chars().count() >= 18, "{cut}");
    }

    #[test]
    fn urls_are_split_into_clickable_segments() {
        assert_eq!(
            segments("看 https://example.com/a?b=1，再聊"),
            vec![
                Segment::Text("看 "),
                Segment::Link("https://example.com/a?b=1"),
                Segment::Text("，再聊"),
            ]
        );
    }

    #[test]
    fn trailing_punctuation_stays_out_of_the_link() {
        assert_eq!(
            segments("见 https://example.com/x."),
            vec![
                Segment::Text("见 "),
                Segment::Link("https://example.com/x"),
                Segment::Text("."),
            ]
        );
    }

    #[test]
    fn plain_text_has_no_link_segments() {
        assert_eq!(segments("没有链接"), vec![Segment::Text("没有链接")]);
    }

    #[test]
    fn qr_url_prefers_the_selected_link() {
        let whole = "a https://whole.example/x b";
        let selected = "看 https://picked.example/y 这个";

        assert_eq!(
            qr_url(selected, whole).as_deref(),
            Some("https://picked.example/y")
        );
    }

    #[test]
    fn qr_url_falls_back_to_the_whole_message() {
        assert_eq!(
            qr_url("  ", "见 https://whole.example/x。").as_deref(),
            Some("https://whole.example/x")
        );
    }

    #[test]
    fn qr_url_ignores_a_selection_without_a_link() {
        assert_eq!(qr_url("只是文字", "见 https://whole.example/x"), None);
    }

    #[test]
    fn width_estimate_uses_the_longest_line() {
        assert_eq!(estimate_width("abc\n中"), 21.0);
        assert!(estimate_width(&"字".repeat(40)) > TEXT_MAX);
    }
}

/* ---------- 扫码 ---------- */

fn qr(dark: bool) -> impl IntoElement {
    let url = crate::qr::pair_url();
    let t = tr(state::state().lang.get());

    let card: AnyElement = match crate::qr::image_source(&url, crate::qr::SIZE) {
        Some(source) => view()
            .rounded(px(theme::RADIUS_ITEM))
            .bg(|| theme::white())
            .p(px(10.0))
            .child(image(source).w(px(crate::qr::SIZE)).h(px(crate::qr::SIZE)))
            .into_element(),
        None => view()
            .w(px(crate::qr::SIZE + 20.0))
            .h(px(crate::qr::SIZE + 20.0))
            .rounded(px(theme::RADIUS_ITEM))
            .items_center()
            .justify_center()
            .bg(move || theme::surface(dark))
            .border(px(1.0))
            .border_color(move || theme::line(dark))
            .child(
                text(t.qr_failed)
                    .text_size(px(theme::FS_SMALL))
                    .text_color(|| theme::muted()),
            )
            .into_element(),
    };

    view()
        .flex_1()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme::GAP))
        .child(card)
        .child(
            text(url)
                .text_size(px(theme::FS_SMALL))
                .text_color(|| theme::muted()),
        )
}

/* ---------- 我的名片 ---------- */

/// 我的名片：大头像 + 头像选择、在线状态（只读）、昵称（从设置页移入）、IPv4/IPv6。
fn profile(s: Rc<State>, dark: bool) -> impl IntoElement {
    let t = tr(s.lang.get());
    let back = s.clone();
    let name = s.name_text();
    let auto = s.auto_name();
    let ipv4 = s.my_ipv4();
    let ipv6 = s.my_ipv6();
    let name_change = s.clone();
    let name_submit = s.clone();
    let preview_name = s.name.clone();
    let preview_avatar = s.avatar.clone();

    view()
        .flex_col()
        .gap(px(8.0))
        .flex_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(3.0))
                .window_drag(false)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(3.0))
                        .child(icons::icon(Icon::Back, 14.0, theme::muted()))
                        .child(
                            text(t.action_back)
                                .text_size(px(theme::FS_SMALL))
                                .text_color(|| theme::muted()),
                        )
                        .on_press(move || back.page.set(Page::People)),
                )
                .child(
                    text(t.profile_title)
                        .flex_1()
                        .text_size(px(theme::FS_SMALL + 1.0))
                        .text_color(move || theme::text_color(dark)),
                ),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap(px(theme::GAP))
                    .child(
                        dynamic(move || {
                            // 头像/昵称变化立即重画（这里必须用 get() 建立订阅）
                            widgets::avatar(
                                preview_name.get(),
                                preview_avatar.get(),
                                64.0,
                                true,
                                dark,
                                None,
                            )
                        }),
                    )
                    .child(widgets::section(t.profile_status))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .w_full()
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded(px(theme::RADIUS_ITEM))
                            .bg(move || theme::surface(dark))
                            .border(px(1.0))
                            .border_color(move || theme::line(dark))
                            .child(
                                view()
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .rounded(px(4.0))
                                    .bg(|| theme::success()),
                            )
                            .child(
                                text(t.status_online)
                                    .flex_1()
                                    .text_size(px(theme::FS_SMALL))
                                    .text_color(move || theme::text_color(dark)),
                            ),
                    )
                    .child(widgets::section(t.setup_name))
                    .child(
                        input()
                            .default_value(name)
                            .placeholder(auto)
                            .max_length(crate::state::NAME_LIMIT as u32)
                            .text_size(px(13.0))
                            .text_color(move || theme::text_color(dark))
                            .on_change(move |value: &str| name_change.stage_name(value))
                            .on_submit(move |value: &str| {
                                name_submit.stage_name(value);
                                name_submit.commit_name();
                            })
                            .w_full()
                            .p(px(9.0))
                            .rounded(px(8.0))
                            .bg(move || theme::surface(dark))
                            .border(px(1.0))
                            .border_color(move || theme::line(dark))
                            .window_drag(false),
                    )
                    .child(
                        text(t.rename_too_long)
                            .text_size(px(theme::FS_SMALL))
                            .text_color(|| theme::muted()),
                    )
                    .child(widgets::section(t.profile_avatar))
                    .child(dynamic(move || {
                        // 选中格要跟着 avatar 信号走：点击后立即换边框高亮
                        let avatar_now = s.avatar.get();
                        let name_now = s.name.get_untracked();
                        let mut picker =
                            view().flex_row().flex_wrap().gap(px(8.0)).w_full();

                        for id in 0..=crate::avatar::COUNT {
                            picker = picker.child(avatar_choice(
                                &s,
                                id,
                                avatar_now,
                                name_now.clone(),
                                dark,
                            ));
                        }

                        picker
                    }))
                    .child(widgets::section(t.profile_address))
                    .child(info_row("IPv4", ipv4, dark))
                    .child(info_row("IPv6", ipv6, dark)),
            ),
        )
}

/// 头像选择里的一格：当前选中的描品牌色边
fn avatar_choice(
    s: &Rc<State>,
    id: u8,
    active_id: u8,
    name: String,
    dark: bool,
) -> impl IntoElement {
    let active = active_id == id;
    let pick = s.clone();

    view()
        .w(px(44.0))
        .h(px(44.0))
        .items_center()
        .justify_center()
        .rounded(px(22.0))
        .border(px(if active { 2.0 } else { 1.0 }))
        .border_color(if active {
            theme::brand()
        } else {
            theme::line(dark)
        })
        .on_press(move || pick.set_avatar(id))
        .child(widgets::avatar(name, id, 34.0, true, dark, None))
}

/// 名片页的一行信息：左标签右值；值为空显示「—」
fn info_row(label: &'static str, value: String, dark: bool) -> impl IntoElement {
    let shown = if value.is_empty() {
        "—".to_owned()
    } else {
        value
    };

    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .w_full()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(theme::RADIUS_ITEM))
        .bg(move || theme::surface(dark))
        .border(px(1.0))
        .border_color(move || theme::line(dark))
        .child(
            text(label)
                .text_size(px(theme::FS_SMALL))
                .text_color(|| theme::muted()),
        )
        .child(
            text(shown)
                .flex_1()
                .truncate()
                .text_size(px(theme::FS_SMALL))
                .text_color(move || theme::text_color(dark)),
        )
}

/* ---------- 设置 ---------- */

fn setup(s: Rc<State>, t: &'static Tr, dark: bool) -> impl IntoElement {
    // 昵称编辑移到了「我的名片」页；这里只剩外观与接收开关
    let pet = s.pet.get();

    let dark_toggle = s.clone();
    let pet_toggle = s.clone();

    let mut column = view()
        .flex_col()
        .gap(px(theme::GAP))
        .child(widgets::section(t.setup_dark))
        .child(widgets::switch(dark, dark, move || {
            let next = !dark_toggle.dark.get();
            dark_toggle.set_dark(next)
        }))
        .child(widgets::section(t.setup_pet))
        .child(widgets::switch(pet, dark, move || {
            let next = !pet_toggle.pet.get();
            pet_toggle.set_pet(next)
        }))
        .child(widgets::section(t.setup_skin))
        .child(
            view()
                .flex_row()
                .gap(px(6.0))
                .child(skin_choice(t.skin_raven, Skin::Raven, s.clone()))
                .child(skin_choice(t.skin_kangaroo, Skin::Kangaroo, s.clone()))
                .child(skin_choice(t.skin_whale, Skin::Whale, s.clone()))
                .child(skin_choice(t.skin_boat, Skin::Boat, s.clone())),
        );

    column = column
        .child(widgets::section(t.setup_language_debug))
        .child(lang_trigger(s.clone()))
        .child(widgets::section(t.subnets_title))
        .child(subnets_trigger(s.clone()))
        .child(developer_row(dark));

    scroll().flex_1().child(column)
}

/// 本项目仓库主页（由 git remote `nextwhale/RavenChat` 得到）
const REPO_URL: &str = "https://github.com/nextwhale/RavenChat";

/// 设置页底部的开发者信息行：目前只放一个 GitHub 图标，
/// 点击用系统浏览器打开仓库主页。
fn developer_row(dark: bool) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .w_full()
        .py(px(9.0))
        .rounded(px(theme::RADIUS_ITEM))
        .bg(move || theme::surface(dark))
        .border(px(1.0))
        .border_color(move || theme::line(dark))
        .window_drag(false)
        .on_press(|| {
            let _ = open_url(REPO_URL);
        })
        .child(icons::icon(Icon::Github, 18.0, theme::muted()))
}

/// 语言行：点开进入独立的语言列表页
fn lang_trigger(s: Rc<State>) -> impl IntoElement {
    let current = s.lang.get();
    let dark = s.dark.get();

    view()
        .flex_row()
        .items_center()
        .w_full()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(theme::RADIUS_ITEM))
        .bg(move || theme::surface(dark))
        .border(px(1.0))
        .border_color(move || theme::line(dark))
        .window_drag(false)
        .on_press(move || s.page.set(Page::Lang))
        .child(
            text(current.native())
                .flex_1()
                // 语言名按各自文字书写，但整行统一左对齐：
                // 默认 Auto 会把阿拉伯语这类 RTL 文本推到右边，物理左对齐避免它独占一行靠右
                .text_left()
                .text_size(px(theme::FS_SMALL))
                .text_color(move || theme::text_color(dark)),
        )
        .child(
            text("▾")
                .text_size(px(theme::FS_SMALL))
                .text_color(|| theme::muted()),
        )
}

/// 连接网段行：显示已勾选数量，点开进入网段多选页
fn subnets_trigger(s: Rc<State>) -> impl IntoElement {
    let dark = s.dark.get();
    let extra = s.selected_subnets().len();
    let t = tr(s.lang.get());

    view()
        .flex_row()
        .items_center()
        .w_full()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(theme::RADIUS_ITEM))
        .bg(move || theme::surface(dark))
        .border(px(1.0))
        .border_color(move || theme::line(dark))
        .window_drag(false)
        // 探测在点击事件里触发（不能在渲染期改 signal，否则面板重入重建会闪隐）
        .on_press(move || {
            s.page.set(Page::Subnets);
            s.probe_subnets();
        })
        .child(
            text(if extra > 0 {
                t.subnets_all.replace("{}", &extra.to_string())
            } else {
                t.subnets_local_only.to_owned()
            })
            .flex_1()
            .text_size(px(theme::FS_SMALL))
            .text_color(move || theme::text_color(dark)),
        )
        .child(
            text("▾")
                .text_size(px(theme::FS_SMALL))
                .text_color(|| theme::muted()),
        )
}

/// 语言列表：独立一页，永远在可视区域内，比浮层可靠（面板只有 380 高）
fn lang_page(s: Rc<State>, dark: bool) -> impl IntoElement {
    let current = s.lang.get();
    let back = s.clone();
    let t = tr(s.lang.get());

    let mut list = view().flex_col().gap(px(2.0)).w_full();

    for lang in Lang::ALL {
        let pick = s.clone();
        let active = lang == current;

        list = list.child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(10.0))
                .window_drag(false)
                .bg(move || {
                    if active {
                        theme::brand().alpha(0.16)
                    } else {
                        theme::clear()
                    }
                })
                .on_press(move || {
                    pick.set_lang(lang);
                    pick.page.set(Page::Setup);
                })
                .child(
                    text(lang.native())
                        .flex_1()
                        // 物理左对齐：默认 Auto 会把阿拉伯语这类 RTL 文本推到右边，
                        // 导致只有它靠右、和其他语言不齐；物理左对齐在 RTL 下也不翻转
                        .text_left()
                        .text_size(px(theme::FS_SMALL))
                        .text_color(move || {
                            if active {
                                theme::brand()
                            } else {
                                theme::text_color(dark)
                            }
                        }),
                )
                .child(
                    text(if active { "✓" } else { "" })
                        .text_size(px(theme::FS_SMALL))
                        .text_color(|| theme::brand()),
                ),
        );
    }

    view()
        .flex_col()
        .gap(px(8.0))
        .flex_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .window_drag(false)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(3.0))
                        .child(icons::icon(Icon::Back, 14.0, theme::muted()))
                        .child(
                            text(t.action_back)
                                .text_size(px(theme::FS_SMALL))
                                .text_color(|| theme::muted()),
                        )
                        .on_press(move || back.page.set(Page::Setup)),
                )
                .child(
                    text(t.setup_language_debug)
                        .flex_1()
                        .text_size(px(theme::FS_SMALL + 1.0))
                        .text_color(move || theme::text_color(dark)),
                ),
        )
        .child(
            scroll()
                .flex_1()
                .rounded(px(theme::RADIUS_ITEM))
                .bg(move || theme::surface(dark))
                .p(px(6.0))
                .child(list),
        )
}

/// 时效选择：独立一页，列表项不会挤出可视区（行内下拉在面板末尾会溢出）
fn ttl_page(s: Rc<State>, dark: bool) -> impl IntoElement {
    let peer_id = s.active.get_untracked().unwrap_or_default();
    let current = s.ttl_minutes(&peer_id);
    let back = s.clone();
    let t = tr(s.lang.get());

    // 关闭 + 各档时效（分钟）
    let options: [(u64, String); 7] = [
        (0, t.ttl_off.to_owned()),
        (30, t.unit_minutes.replace("{}", "30")),
        (60, t.unit_hours.replace("{}", "1")),
        (180, t.unit_hours.replace("{}", "3")),
        (360, t.unit_hours.replace("{}", "6")),
        (720, t.unit_hours.replace("{}", "12")),
        (1440, t.unit_hours.replace("{}", "24")),
    ];

    let mut list = view().flex_col().gap(px(2.0)).w_full();

    for (minutes, label) in options {
        let pick = s.clone();
        let peer = peer_id.clone();
        let active = minutes == current;

        list = list.child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(10.0))
                .window_drag(false)
                .bg(move || {
                    if active {
                        theme::brand().alpha(0.16)
                    } else {
                        theme::clear()
                    }
                })
                .on_press(move || {
                    pick.set_ttl(&peer, minutes);
                    pick.page.set(Page::Chat);
                })
                .child(
                    text(label)
                        .flex_1()
                        .text_size(px(theme::FS_SMALL))
                        .text_color(move || {
                            if active {
                                theme::brand()
                            } else {
                                theme::text_color(dark)
                            }
                        }),
                )
                .child(
                    text(if active { "✓" } else { "" })
                        .text_size(px(theme::FS_SMALL))
                        .text_color(|| theme::brand()),
                ),
        );
    }

    view()
        .flex_col()
        .gap(px(8.0))
        .flex_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .window_drag(false)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(3.0))
                        .child(icons::icon(Icon::Back, 14.0, theme::muted()))
                        .child(
                            text(t.action_back)
                                .text_size(px(theme::FS_SMALL))
                                .text_color(|| theme::muted()),
                        )
                        .on_press(move || back.page.set(Page::Chat)),
                )
                .child(
                    text(t.ttl_title)
                        .flex_1()
                        .text_size(px(theme::FS_SMALL + 1.0))
                        .text_color(move || theme::text_color(dark)),
                ),
        )
        .child(
            scroll()
                .flex_1()
                .rounded(px(theme::RADIUS_ITEM))
                .bg(move || theme::surface(dark))
                .p(px(6.0))
                .child(list),
        )
        .child(
            text(if current > 0 {
                t.ttl_hint_on
            } else {
                t.ttl_hint_off
            })
            .text_size(px(theme::FS_SMALL - 1.0))
            .text_color(|| theme::muted()),
        )
}

/// 连接网段多选页：本机网段只读必选，其余候选勾选后周期性单播扫描。
/// 独立一页（同 lang_page 的理由：行内控件会挤出面板可视区）。
fn subnets_page(s: Rc<State>, dark: bool) -> impl IntoElement {
    let back = s.clone();
    let probing = s.subnets_probing.get_untracked();
    let own = s.own_subnets();
    let candidates = s.subnet_candidates.get_untracked();
    let selected: std::collections::HashSet<String> = s.selected_subnets().into_iter().collect();
    let t = tr(s.lang.get());

    let mut list = view().flex_col().gap(px(2.0)).w_full();

    // 本机网段：置顶、必选、不可点
    for net in &own {
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(10.0))
                .bg(move || theme::brand().alpha(0.16))
                .child(
                    text(net.clone())
                        .flex_1()
                        .text_size(px(theme::FS_SMALL))
                        .text_color(move || theme::brand()),
                )
                .child(
                    text("✓")
                        .text_size(px(theme::FS_SMALL))
                        .text_color(|| theme::brand()),
                ),
        );
    }

    // 候选网段：点按勾选/取消
    for net in &candidates {
        let pick = s.clone();
        let net_owned = net.clone();
        let active = selected.contains(net);

        list = list.child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(10.0))
                .window_drag(false)
                .bg(move || {
                    if active {
                        theme::brand().alpha(0.16)
                    } else {
                        theme::clear()
                    }
                })
                .on_press(move || pick.toggle_subnet(&net_owned))
                .child(
                    text(net.clone())
                        .flex_1()
                        .text_size(px(theme::FS_SMALL))
                        .text_color(move || {
                            if active {
                                theme::brand()
                            } else {
                                theme::text_color(dark)
                            }
                        }),
                )
                .child(
                    text(if active { "✓" } else { "" })
                        .text_size(px(theme::FS_SMALL))
                        .text_color(|| theme::brand()),
                ),
        );
    }

    view()
        .flex_col()
        .gap(px(8.0))
        .flex_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .window_drag(false)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(3.0))
                        .child(icons::icon(Icon::Back, 14.0, theme::muted()))
                        .child(
                            text(t.action_back)
                                .text_size(px(theme::FS_SMALL))
                                .text_color(|| theme::muted()),
                        )
                        .on_press(move || back.page.set(Page::Setup)),
                )
                .child(
                    text(t.subnets_title)
                        .flex_1()
                        .text_size(px(theme::FS_SMALL + 1.0))
                        .text_color(move || theme::text_color(dark)),
                ),
        )
        .child(
            scroll()
                .flex_1()
                .rounded(px(theme::RADIUS_ITEM))
                .bg(move || theme::surface(dark))
                .p(px(6.0))
                .child(list),
        )
        .child(
            text(if probing {
                t.subnets_probing
            } else if candidates.is_empty() {
                t.subnets_empty
            } else {
                t.subnets_hint
            })
            .text_size(px(theme::FS_SMALL - 1.0))
            .text_color(|| theme::muted()),
        )
}

fn skin_choice(label: &'static str, skin: Skin, s: Rc<State>) -> impl IntoElement {
    let active = s.skin.get() == skin;

    view()
        .w(px(72.0))
        .py(px(7.0))
        .items_center()
        .rounded(px(999.0))
        .bg(move || {
            if active {
                theme::brand()
            } else {
                theme::surface(true)
            }
        })
        .border(px(1.0))
        .border_color(move || {
            if active {
                theme::clear()
            } else {
                theme::line(true)
            }
        })
        .child(
            text(label)
                .text_size(px(theme::FS_SMALL))
                .text_color(move || {
                    if active {
                        theme::white()
                    } else {
                        theme::muted()
                    }
                }),
        )
        .on_press(move || s.set_skin(skin))
}
