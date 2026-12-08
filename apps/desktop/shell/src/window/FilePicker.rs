use std::sync::atomic::{AtomicU8, Ordering};

/// Native sheets temporarily own focus. Their parent must stay visible until completion.
#[derive(Default)]
pub(crate) struct FilePicker {
    _owner: AtomicU8
}

impl FilePicker {
    pub(crate) fn begin(&self, window: &str) -> Option<super::FilePickerGuard<'_>> {
        let owner = _owner(window)?;
        self._owner
            .compare_exchange(0, owner, Ordering::AcqRel, Ordering::Acquire)
            .ok()?;
        Some(super::FilePickerGuard::new(self))
    }

    pub(crate) fn owns(&self, window: &str) -> bool {
        _owner(window).is_some_and(|owner| self._owner.load(Ordering::Acquire) == owner)
    }

    pub(crate) fn finish(&self) {
        self._owner.store(0, Ordering::Release);
    }
}

fn _owner(window: &str) -> Option<u8> {
    match window {
        "launcher" => Some(1),
        "settings" => Some(2),
        _ => None
    }
}

#[cfg(test)]
#[path = "../../tests/window/FilePicker.rs"]
mod tests;
