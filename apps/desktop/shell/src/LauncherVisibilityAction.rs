/// Sources request an action; the native window remains the sole visibility state.
#[derive(Clone, Copy)]
pub(crate) enum LauncherVisibilityAction {
    Show,
    Toggle,
    Dismiss,
    Blur
}
