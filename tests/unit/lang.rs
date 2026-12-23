use super::*;

#[test]
fn catalogs_cover_all_messages() {
    fn ids(text: &str) -> std::collections::BTreeSet<&str> {
        text.lines()
            .map(|line| line.split_once(" = ").unwrap().0)
            .collect()
    }
    let keys = ids(SOURCE);
    for (code, text) in [
        ("en", include_str!("../../locales/en.ftl")),
        ("zh-Hant", include_str!("../../locales/zh-Hant.ftl")),
        ("ja", include_str!("../../locales/ja.ftl")),
        ("ko", include_str!("../../locales/ko.ftl")),
    ] {
        assert_eq!(ids(text), keys, "{code}");
        select(code);
        assert_eq!(ACTIVE.get().unwrap().len(), keys.len(), "{code}");
    }
}

#[test]
fn system_language_honors_scripts_before_regions() {
    for tag in ["zh-Hant", "zh-TW", "zh_HK.UTF-8", "zh-MO", "ZH-hant-CN"] {
        assert_eq!(locale_code(tag), "zh-Hant", "{tag}");
    }
    for tag in ["zh", "zh-CN", "zh_SG", "zh-Hans-TW"] {
        assert_eq!(locale_code(tag), "zh", "{tag}");
    }
    assert_eq!(locale_code("ja_JP.UTF-8"), "ja");
    assert_eq!(locale_code("ko-KR"), "ko");
    assert_eq!(locale_code("fr-FR"), "en");
    assert_eq!(locale_code("C"), "en");
}

#[test]
fn switching_languages_translates_numbered_outputs_and_preserves_names() {
    for (code, title, bus_name) in [
        ("en", "Mixer", "Output 2"),
        ("zh-Hant", "混音器", "輸出 2"),
        ("ja", "ミキサー", "出力 2"),
        ("ko", "믹서", "출력 2"),
        ("zh", "合成器", "输出 2"),
    ] {
        assert!(choices().iter().any(|(key, _)| key == code));
        select(code);
        assert_eq!(t("合成器"), title);
        assert_eq!(bus("输出 2"), bus_name);
        assert_eq!(bus("Studio A"), "Studio A");
    }
}
