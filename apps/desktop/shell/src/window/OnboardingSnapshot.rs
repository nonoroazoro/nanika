#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OnboardingSnapshot {
    pub(crate) platform: nanika_platform::TargetPlatform,
    pub(crate) localization: nanika_localization::LocalizationSnapshot,
    pub(crate) shortcut: String
}
