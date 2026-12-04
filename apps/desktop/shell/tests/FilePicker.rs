use super::FilePicker;

#[test]
fn native_picker_protects_only_its_parent_and_excludes_concurrent_dialogs() {
    let picker = FilePicker::default();
    assert!(!picker.owns("launcher"));
    let guard = picker.begin("launcher").unwrap();
    assert!(picker.owns("launcher"));
    assert!(!picker.owns("settings"));
    assert!(picker.begin("launcher").is_none());
    assert!(picker.begin("settings").is_none());
    drop(guard);
    assert!(!picker.owns("launcher"));
    let settings = picker.begin("settings").unwrap();
    assert!(picker.owns("settings"));
    assert!(!picker.owns("launcher"));
    drop(settings);
    assert!(!picker.owns("settings"));
}

#[test]
fn cancellation_errors_and_unwinding_release_focus_ownership() {
    let picker = FilePicker::default();
    let cancel = || {
        let _guard = picker.begin("launcher").unwrap();
        None::<String>
    };
    assert_eq!(cancel(), None);
    assert!(!picker.owns("launcher"));
    let failure = || -> Result<(), ()> {
        let _guard = picker.begin("launcher").unwrap();
        Err(())?;
        Ok(())
    };
    assert!(failure().is_err());
    assert!(!picker.owns("launcher"));
    let _ = std::panic::catch_unwind(|| {
        let _guard = picker.begin("launcher").unwrap();
        panic!("picker failed");
    });
    assert!(!picker.owns("launcher"));
    assert!(picker.begin("unknown").is_none());
}
