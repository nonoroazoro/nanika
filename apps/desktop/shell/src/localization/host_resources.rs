use std::sync::OnceLock;

use nanika_localization::{ResourceSet, SupportedLocale};
use nanika_protocol::LocalizedText;

/// Embedded host resources use the same validation and immutable bundles as extension packages.
pub(crate) fn resources() -> Result<&'static ResourceSet, String> {
    static RESOURCES: OnceLock<Result<ResourceSet, String>> = OnceLock::new();
    RESOURCES
        .get_or_init(|| {
            ResourceSet::new(
                SupportedLocale::English,
                [
                    (
                        SupportedLocale::English,
                        vec![(
                            "locales/en.ftl".into(),
                            include_str!("../../locales/en.ftl").into()
                        )]
                    ),
                    (
                        SupportedLocale::SimplifiedChinese,
                        vec![(
                            "locales/zh-Hans.ftl".into(),
                            include_str!("../../locales/zh-Hans.ftl").into()
                        )]
                    )
                ]
                .into(),
                true
            )
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Formats one embedded host resource message id for the active platform and locale.
pub(crate) fn format(
    locale: SupportedLocale,
    message_id: &str,
    max_bytes: usize
) -> Result<String, String> {
    format_message(locale, &nanika_protocol::message(message_id, []), max_bytes)
}

/// Formats a structured host message for the active platform and locale.
pub(crate) fn format_message(
    locale: SupportedLocale,
    message: &LocalizedText,
    max_bytes: usize
) -> Result<String, String> {
    resources()?.format(
        locale,
        message,
        nanika_platform::target_platform().as_str(),
        max_bytes,
        false
    )
}
