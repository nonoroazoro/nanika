/// Releases focus ownership on selection, cancellation, errors and unwinding.
pub(crate) struct FilePickerGuard<'a> {
    _picker: &'a crate::FilePicker
}

impl<'a> FilePickerGuard<'a> {
    pub(crate) fn new(picker: &'a crate::FilePicker) -> Self {
        Self { _picker: picker }
    }
}

impl Drop for FilePickerGuard<'_> {
    fn drop(&mut self) {
        self._picker.finish();
    }
}
