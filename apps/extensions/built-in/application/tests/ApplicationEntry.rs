use crate::ApplicationEntry;
use crate::ApplicationEntryData;

#[test]
fn location_actions_follow_the_application_kind_without_launching() {
    let mut app = entry(0, "Example");
    for kind in ["executable", "windows-shell-link", "macos-bundle"] {
        app.launch_kind = kind.to_owned();
        assert!(
            app.actions()
                .iter()
                .any(|action| action.id == "application.reveal")
        );
        assert_eq!(
            app.actions()
                .iter()
                .any(|action| action.id == "application.revealTarget"),
            kind == "windows-shell-link"
        );
        let actions = app.actions();
        let bindings = actions
            .iter()
            .filter(|action| action.shortcut.is_some())
            .collect::<Vec<_>>();
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].id, "application.reveal");
        assert_eq!(
            bindings[0].shortcut,
            Some(Box::new(nanika_protocol::ActionShortcut::primary("Enter")))
        );
        nanika_protocol::validate_actions(&actions).unwrap();
        assert!(matches!(app.host_request("application.reveal").unwrap(),
            nanika_protocol::HostServiceRequest::RevealPath { path } if path == app.target_path));
    }
    app.launch_kind = "windows-packaged".to_owned();
    assert_eq!(app.actions().len(), 1);
    assert!(app.actions().iter().all(|action| action.shortcut.is_none()));
    assert!(app.host_request("application.reveal").is_err());
    assert!(app.host_request("application.revealTarget").is_err());
    assert!(app.host_request("unknown").is_err());
}

#[test]
fn localized_names_keep_complete_original_names_searchable() {
    let mut localized = entry(0, "图书");
    localized.normalized_tokens = "books\nbook reader".to_owned();

    let candidate = localized.candidate();

    assert_eq!(candidate.title, "图书".into());
    assert_eq!(
        candidate.aliases,
        ["books", "book reader"].map(nanika_protocol::LocalizedText::from)
    );
}

fn entry(index: usize, name: &str) -> ApplicationEntry {
    let normalized_name = name.to_lowercase();
    ApplicationEntry::new(ApplicationEntryData {
        localized_names: Default::default(),
        entry_id: format!("app.{index}"),
        source_key: format!("source.{index}"),
        display_name: name.to_owned(),
        normalized_name: normalized_name.clone(),
        normalized_tokens: normalized_name,
        launch_kind: "executable".to_owned(),
        target_path: format!("Application-{index}.exe"),
        arguments_json: r#"{"kind":"structured","values":[]}"#.to_owned(),
        icon_key: "fallback".to_owned(),
        icon_source: None,
        priority: 0
    })
}

#[test]
fn packaged_applications_use_typed_native_activation_without_command_reconstruction() {
    let mut app = entry(1, "Registered application");
    app.launch_kind = "windows-packaged".into();
    app.target_path = "Example.App_123456789abcd!Main".into();
    assert_eq!(
        app.launch_descriptor().unwrap(),
        nanika_protocol::LaunchDescriptor::WindowsPackagedApplication {
            app_user_model_id: app.target_path.clone()
        }
    );
    app.launch_kind = "unknown".into();
    assert!(app.launch_descriptor().is_err());
}
