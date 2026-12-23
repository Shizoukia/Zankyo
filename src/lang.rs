use fluent_bundle::{FluentBundle, FluentResource};
use std::{cell::Cell, collections::HashMap, sync::LazyLock};
static EN: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let bundle = |code: &str, text: &str| {
        let locale: unic_langid::LanguageIdentifier = code.parse().unwrap();
        let mut b = FluentBundle::new(vec![locale]);
        b.add_resource(FluentResource::try_new(text.to_owned()).unwrap())
            .unwrap();
        b
    };
    let zh = bundle("zh", include_str!("../locales/zh.ftl"));
    let en = bundle("en", include_str!("../locales/en.ftl"));
    include_str!("../locales/zh.ftl")
        .lines()
        .filter_map(|line| {
            let id = line.split_once(" = ")?.0;
            let render = |b: &FluentBundle<FluentResource>| -> Option<String> {
                b.format_pattern(b.get_message(id)?.value()?, None, &mut vec![])
                    .into_owned()
                    .into()
            };
            Some((render(&zh)?, render(&en)?))
        })
        .collect()
});
thread_local! {static ENGLISH:Cell<bool>=const{Cell::new(false)};}
pub fn select(lang: &str) {
    static SYSTEM: LazyLock<String> =
        LazyLock::new(|| sys_locale::get_locale().unwrap_or_else(|| "zh".into()));
    let code = if lang.is_empty() {
        SYSTEM.as_str()
    } else {
        lang
    };
    ENGLISH.set(!code.starts_with("zh"));
}
pub fn t(s: &str) -> &str {
    if ENGLISH.get() {
        EN.get(s).map_or(s, String::as_str)
    } else {
        s
    }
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
