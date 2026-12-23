use fluent_bundle::{FluentBundle, FluentResource};
use std::{cell::Cell, collections::HashMap, sync::LazyLock};

type Messages = HashMap<String, String>;
const SOURCE: &str = include_str!("../locales/zh.ftl");

fn translations(code: &str, text: &str) -> Messages {
    let bundle = |code: &str, text: &str| {
        let locale: unic_langid::LanguageIdentifier = code.parse().unwrap();
        let mut b = FluentBundle::new(vec![locale]);
        b.add_resource(FluentResource::try_new(text.to_owned()).unwrap())
            .unwrap();
        b
    };
    let zh = bundle("zh", SOURCE);
    let target = bundle(code, text);
    SOURCE
        .lines()
        .filter_map(|line| {
            let id = line.split_once(" = ")?.0;
            let render = |b: &FluentBundle<FluentResource>| {
                let mut errors = Vec::new();
                let value = b.format_pattern(b.get_message(id)?.value()?, None, &mut errors);
                (errors.is_empty() && !value.trim().is_empty()).then(|| value.into_owned())
            };
            Some((render(&zh)?, render(&target)?))
        })
        .collect()
}

static EN: LazyLock<Messages> =
    LazyLock::new(|| translations("en", include_str!("../locales/en.ftl")));
static HANT: LazyLock<Messages> =
    LazyLock::new(|| translations("zh-Hant", include_str!("../locales/zh-Hant.ftl")));
static JA: LazyLock<Messages> =
    LazyLock::new(|| translations("ja", include_str!("../locales/ja.ftl")));
static KO: LazyLock<Messages> =
    LazyLock::new(|| translations("ko", include_str!("../locales/ko.ftl")));

pub fn choices() -> [(String, &'static str); 6] {
    [
        (String::new(), t("跟随系统")),
        ("zh".into(), "简体中文"),
        ("zh-Hant".into(), "繁體中文"),
        ("en".into(), "English"),
        ("ja".into(), "日本語"),
        ("ko".into(), "한국어"),
    ]
}

fn locale_code(code: &str) -> &'static str {
    let tag = code.split(['.', '@']).next().unwrap_or_default();
    let Ok(locale) = tag.parse::<unic_langid::LanguageIdentifier>() else {
        return "en";
    };
    let script = locale.script.as_ref().map(|s| s.as_str());
    let region = locale.region.as_ref().map(|r| r.as_str());
    match (locale.language.as_str(), script, region) {
        ("zh", Some("Hant"), _) | ("zh", None, Some("TW" | "HK" | "MO")) => "zh-Hant",
        ("zh", _, _) => "zh",
        ("ja", _, _) => "ja",
        ("ko", _, _) => "ko",
        _ => "en",
    }
}

thread_local! {static ACTIVE: Cell<Option<&'static Messages>> = const { Cell::new(None) };}

pub fn select(lang: &str) {
    static SYSTEM: LazyLock<&str> = LazyLock::new(|| {
        sys_locale::get_locale()
            .as_deref()
            .map_or("en", locale_code)
    });
    let code = match lang {
        "" => *SYSTEM,
        "zh" | "zh-Hant" | "ja" | "ko" | "en" => lang,
        _ => locale_code(lang),
    };
    ACTIVE.set(match code {
        "zh" => None,
        "zh-Hant" => Some(&HANT),
        "ja" => Some(&JA),
        "ko" => Some(&KO),
        _ => Some(&EN),
    });
}

pub fn t(s: &str) -> &str {
    let Some(messages) = ACTIVE.get() else {
        return s;
    };
    messages
        .get(s)
        .or_else(|| EN.get(s))
        .map_or(s, String::as_str)
}

pub fn bus(s: &str) -> String {
    if let Some(n) = s.strip_prefix("输出 ") {
        format!("{} {n}", t("输出"))
    } else {
        t(s).to_owned()
    }
}

#[cfg(test)]
#[path = "../tests/unit/lang.rs"]
mod tests;
