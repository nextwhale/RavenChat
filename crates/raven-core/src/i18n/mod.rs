//! 界面文案：按语言取一份 `const Tr`，字段缺失直接编译失败。
//!
//! 不使用 key 字符串查表，杜绝拼写错漏；新增一条文案只需改
//! `tr_fields!` 一处，19 个语言文件会立刻报缺字段。

mod ar;
mod de;
mod en;
mod es;
mod fr;
mod hi;
mod id;
mod it;
mod ja;
mod ko;
mod ms;
mod pl;
mod pt;
mod ru;
mod th;
mod tr;
mod vi;
mod zh_hans;
mod zh_hant;

/// 应用的英文名（取自英文文案）：文件目录、协议标识等与语言无关的地方统一用它，
/// 后续应用改名只需改 en.rs 一处
pub fn english_name() -> &'static str {
    en::TR.app_name
}

macro_rules! tr_fields {
    ($($field:ident),* $(,)?) => {
        pub struct Tr {
            $(pub $field: &'static str,)*
        }

        impl Tr {
            /// 供测试遍历所有文案
            pub fn values(&self) -> Vec<&'static str> {
                vec![$(self.$field,)*]
            }
        }
    };
}

tr_fields!(
    app_name,
    tray_open_panel,
    tray_qr,
    tray_pet,
    tray_pause,
    tray_autostart,
    tray_quit,
    tab_favorites,
    tab_others,
    empty_favorites,
    empty_lan,
    peers_more,
    status_online,
    status_offline,
    action_favorite,
    action_unfavorite,
    rename_hint,
    rename_too_long,
    setup_name,
    setup_dark,
    setup_pet,
    setup_skin,
    setup_language_debug,
    skin_kangaroo,
    skin_whale,
    skin_boat,
    skin_raven,
    page_recent,
    page_qr,
    page_setup,
    tray_subnets,
    hint_no_tray,
    file_offer,
    action_accept,
    action_reject,
    tab_messages,
    tab_contacts,
    filter_hint,
    empty_messages,
    file_rejected,
    app_tooltip,
    action_back,
    action_send,
    action_copy,
    action_copy_path,
    action_copy_image,
    action_url_qr,
    action_send_file,
    action_screenshot,
    action_reply,
    action_delete,
    action_recall,
    action_open,
    action_cancel,
    file_offer_title,
    chat_placeholder,
    empty_chat,
    notice_image_too_big,
    notice_image_limit,
    notice_screenshot_failed,
    notice_screenshot_hint,
    reply_prefix,
    time_just_now,
    time_minutes_ago,
    time_hours_ago,
    reveal_finder,
    reveal_folder,
    delete_title,
    delete_description,
    recalled_self,
    recalled_peer,
    recalled_reedit_hint,
    recalled_reedit,
    preview_recalled,
    preview_file_tag,
    preview_image_tag,
    qr_failed,
    profile_title,
    profile_status,
    profile_avatar,
    profile_address,
    ttl_title,
    ttl_off,
    ttl_hint_on,
    ttl_hint_off,
    unit_minutes,
    unit_hours,
    unit_days,
    subnets_title,
    subnets_probing,
    subnets_empty,
    subnets_hint,
    subnets_all,
    subnets_local_only,
    contacts_only_favorites,
    notice_picker_failed,
    image_view_title,
    image_broken,
    fallback_peer,
    fallback_phone,
    fallback_file,
    fallback_image,
    pet_menu_main,
    pet_menu_theme,
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    ZhHans,
    ZhHant,
    En,
    Ja,
    Ko,
    Es,
    Pt,
    Fr,
    De,
    It,
    Ru,
    Tr,
    Vi,
    Id,
    Ar,
    Hi,
    Th,
    Ms,
    Pl,
}

impl Lang {
    pub const ALL: [Lang; 19] = [
        Lang::ZhHans,
        Lang::ZhHant,
        Lang::En,
        Lang::Ja,
        Lang::Ko,
        Lang::Es,
        Lang::Pt,
        Lang::Fr,
        Lang::De,
        Lang::It,
        Lang::Ru,
        Lang::Tr,
        Lang::Vi,
        Lang::Id,
        Lang::Ar,
        Lang::Hi,
        Lang::Th,
        Lang::Ms,
        Lang::Pl,
    ];

    /// 只看主语言标签；`zh` 再看地区决定简繁，`in` 视为 `id`
    pub fn from_tag(tag: &str) -> Lang {
        let normalized = tag.replace('_', "-").to_ascii_lowercase();
        let mut parts = normalized.split('-');
        let primary = parts.next().unwrap_or_default();
        let region = parts.next().unwrap_or_default();

        match primary {
            "zh" => match region {
                "tw" | "hk" | "mo" => Lang::ZhHant,
                _ => Lang::ZhHans,
            },
            "ja" => Lang::Ja,
            "ko" => Lang::Ko,
            "es" => Lang::Es,
            "pt" => Lang::Pt,
            "fr" => Lang::Fr,
            "de" => Lang::De,
            "it" => Lang::It,
            "ru" => Lang::Ru,
            "tr" => Lang::Tr,
            "vi" => Lang::Vi,
            "id" | "in" => Lang::Id,
            "ar" => Lang::Ar,
            "hi" => Lang::Hi,
            "th" => Lang::Th,
            "ms" => Lang::Ms,
            "pl" => Lang::Pl,
            "en" => Lang::En,
            _ => Lang::En,
        }
    }

    /// 跟随系统语言
    pub fn detect() -> Lang {
        sys_locale::get_locale()
            .map(|tag| Lang::from_tag(&tag))
            .unwrap_or(Lang::En)
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::ZhHans => "zh-Hans",
            Lang::ZhHant => "zh-Hant",
            Lang::En => "en",
            Lang::Ja => "ja",
            Lang::Ko => "ko",
            Lang::Es => "es",
            Lang::Pt => "pt",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::It => "it",
            Lang::Ru => "ru",
            Lang::Tr => "tr",
            Lang::Vi => "vi",
            Lang::Id => "id",
            Lang::Ar => "ar",
            Lang::Hi => "hi",
            Lang::Th => "th",
            Lang::Ms => "ms",
            Lang::Pl => "pl",
        }
    }

    /// 语言自己的名字（下拉选项里用，别翻译成当前界面语言）
    pub fn native(self) -> &'static str {
        match self {
            Lang::ZhHans => "简体中文",
            Lang::ZhHant => "繁體中文",
            Lang::En => "English",
            Lang::Ja => "日本語",
            Lang::Ko => "한국어",
            Lang::Es => "Español",
            Lang::Pt => "Português",
            Lang::Fr => "Français",
            Lang::De => "Deutsch",
            Lang::It => "Italiano",
            Lang::Ru => "Русский",
            Lang::Tr => "Türkçe",
            Lang::Vi => "Tiếng Việt",
            Lang::Id => "Bahasa Indonesia",
            Lang::Ar => "العربية",
            Lang::Hi => "हिन्दी",
            Lang::Th => "ไทย",
            Lang::Ms => "Bahasa Melayu",
            Lang::Pl => "Polski",
        }
    }

    /// 只有阿拉伯语需要按右到左排版；V1 不做整窗镜像
    pub fn is_rtl(self) -> bool {
        matches!(self, Lang::Ar)
    }

    pub fn next(self) -> Lang {
        let index = Lang::ALL.iter().position(|lang| *lang == self).unwrap_or(0);
        Lang::ALL[(index + 1) % Lang::ALL.len()]
    }
}

pub fn tr(lang: Lang) -> &'static Tr {
    match lang {
        Lang::ZhHans => &zh_hans::TR,
        Lang::ZhHant => &zh_hant::TR,
        Lang::En => &en::TR,
        Lang::Ja => &ja::TR,
        Lang::Ko => &ko::TR,
        Lang::Es => &es::TR,
        Lang::Pt => &pt::TR,
        Lang::Fr => &fr::TR,
        Lang::De => &de::TR,
        Lang::It => &it::TR,
        Lang::Ru => &ru::TR,
        Lang::Tr => &tr::TR,
        Lang::Vi => &vi::TR,
        Lang::Id => &id::TR,
        Lang::Ar => &ar::TR,
        Lang::Hi => &hi::TR,
        Lang::Th => &th::TR,
        Lang::Ms => &ms::TR,
        Lang::Pl => &pl::TR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_is_registered() {
        for lang in Lang::ALL {
            let t = tr(lang);
            assert!(!t.app_name.is_empty(), "{} 缺少 app_name", lang.code());
            assert!(
                t.values().iter().all(|value| !value.trim().is_empty()),
                "{} 有空文案",
                lang.code()
            );
        }
    }

    #[test]
    fn detects_required_locales() {
        assert_eq!(Lang::from_tag("ko-KR"), Lang::Ko);
        assert_eq!(Lang::from_tag("tr"), Lang::Tr);
        assert_eq!(Lang::from_tag("vi-VN"), Lang::Vi);
        assert_eq!(Lang::from_tag("id-ID"), Lang::Id);
        assert_eq!(Lang::from_tag("ar-EG"), Lang::Ar);
        assert_eq!(Lang::from_tag("hi-IN"), Lang::Hi);
        assert_eq!(Lang::from_tag("th-TH"), Lang::Th);
        assert_eq!(Lang::from_tag("ms-MY"), Lang::Ms);
        assert_eq!(Lang::from_tag("pl-PL"), Lang::Pl);
        assert_eq!(Lang::from_tag("zh-TW"), Lang::ZhHant);
        assert_eq!(Lang::from_tag("zh-CN"), Lang::ZhHans);
        assert_eq!(Lang::from_tag("xx-YY"), Lang::En);
    }

    #[test]
    fn cycles_through_all_languages() {
        let mut lang = Lang::ZhHans;
        for _ in 0..Lang::ALL.len() {
            lang = lang.next();
        }
        assert_eq!(lang, Lang::ZhHans);
    }

    #[test]
    fn only_arabic_is_rtl() {
        for lang in Lang::ALL {
            assert_eq!(lang.is_rtl(), lang == Lang::Ar, "{}", lang.code());
        }
    }
}
