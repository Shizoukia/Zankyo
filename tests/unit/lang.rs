use super::*;

#[test]
fn languages() {
    select("en");
    assert_eq!(t("合成器"), "Mixer");
    assert_eq!(
        EN.len(),
        include_str!("../../locales/zh.ftl").lines().count()
    );
    select("zh");
    assert_eq!(t("合成器"), "合成器");
}
