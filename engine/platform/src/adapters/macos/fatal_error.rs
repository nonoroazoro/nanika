/// Report startup failure before the shared WebView can be created.
pub fn report(message: &str) {
    eprintln!("{message}");
    #[cfg(not(test))]
    if std::env::var_os("NANIKA_HEADLESS").is_none()
        && let Some(mtm) = objc2_foundation::MainThreadMarker::new()
    {
        objc2::rc::autoreleasepool(|_| {
            use objc2_app_kit::{NSAlert, NSAlertStyle, NSApplication};
            use objc2_foundation::NSString;

            let _app = NSApplication::sharedApplication(mtm);
            let alert = NSAlert::new(mtm);
            alert.setAlertStyle(NSAlertStyle::Critical);
            alert.setMessageText(&NSString::from_str("Nanika"));
            alert.setInformativeText(&NSString::from_str(message));
            alert.runModal();
        });
    }
}
