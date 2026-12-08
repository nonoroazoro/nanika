use std::sync::{Mutex, atomic::AtomicBool};

#[derive(Default)]
pub(crate) struct SettingsWindow {
    pub(crate) navigation: Mutex<crate::settings::SettingsNavigation>,
    pub(crate) creation: Mutex<()>,
    pub(crate) ready: AtomicBool,
    pub(crate) requested: AtomicBool,
    pub(crate) maximized: AtomicBool
}
