use cpui::i18n::Translations;

#[cfg(test)]
pub(crate) fn test_locale(language: &str) -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // Each test reinstalls the catalog. An earlier assertion must not poison unrelated tests.
    let guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    translations().install();
    cpui::i18n::set_language(language);
    guard
}

/// Returns the localized application name. Install the translations before calling this function.
pub fn app_name() -> String {
    cpui::t!("app-name").to_string()
}

/// Registers English first so CPUI can fall back to it when the system locale has no match.
pub fn translations() -> Translations {
    Translations::new()
        .add("en-US", include_str!("../locales/en-US.ftl"))
        .add("zh-CN", include_str!("../locales/zh-CN.ftl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_have_matching_messages_and_variables() {
        let problems = translations().check();
        assert!(problems.is_empty(), "{problems:?}");
    }
}
