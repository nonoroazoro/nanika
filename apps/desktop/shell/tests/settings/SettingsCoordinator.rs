use std::sync::{Arc, mpsc};
use std::time::Duration;

use nanika_localization::{LanguagePreference, LocalizationSnapshot};

use super::super::{
    HostPreferencesState, SettingsCoordinator, SettingsEvent, SettingsNavigation,
    SettingsSaveResult
};
use crate::ShellLifecycle;

#[test]
fn send_event_delivers_without_holding_applications_lock() {
    let coordinator = Arc::new(
        SettingsCoordinator::new(
            Arc::new(ShellLifecycle::default()),
            LocalizationSnapshot::default()
        )
        .unwrap()
    );
    let observer = Arc::clone(&coordinator);
    let (sent_tx, sent_rx) = mpsc::channel();
    let channel = tauri::ipc::Channel::new(move |_| {
        // Re-entering SettingsCoordinator inside Channel::send must never deadlock.
        assert!(observer.active_session_id().is_some());
        sent_tx.send(()).unwrap();
        Ok(())
    });
    coordinator.subscribe(1, channel);
    coordinator.send_event(SettingsEvent::Closed).unwrap();
    sent_rx.recv_timeout(Duration::from_secs(1)).unwrap();
}

#[test]
fn dedicated_delivery_publishes_coalesced_localization_updates() {
    let coordinator = SettingsCoordinator::new(
        Arc::new(ShellLifecycle::default()),
        LocalizationSnapshot::default()
    )
    .unwrap();
    let (received_tx, received_rx) = mpsc::channel();
    let channel = tauri::ipc::Channel::new(move |body| {
        let tauri::ipc::InvokeResponseBody::Json(json) = body else {
            panic!("expected JSON");
        };
        received_tx.send(json).unwrap();
        Ok(())
    });
    coordinator.subscribe(42, channel);
    let next = LocalizationSnapshot::default()
        .updated(LanguagePreference::SimplifiedChinese, None)
        .unwrap();
    coordinator.publish_localization(next);
    let json = received_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(json.contains("\"type\":\"localization\""));
    assert!(json.contains("\"locale\":\"zh-Hans\""));
}

#[test]
fn read_settings_and_directory_property_and_consolidated_save_work_end_to_end() {
    let root = std::env::temp_dir().join(format!(
        "nanika-settings-coord-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let paths = nanika_storage::NanikaPaths::from_home(&root);
    let target = nanika_platform::target_triple();
    let binary = std::env::current_exe().unwrap();
    let manifest = serde_json::json!({
        "format": "nanika-extension", "manifestVersion": 1,
        "id": "nanika.settingsfixture", "name": "Fixture", "icon": "assets/icon.png",
        "version": "0.1.0", "hostApi": "^0.1", "activation": "onDemand",
        "targets": { target: {
            "entrypoint": format!("bin/{target}/{}", binary.file_name().unwrap().to_str().unwrap())
        } },
        "runtime": { "protocol": "nanika", "protocolVersion": 1 },
        "contributes": {
            "configuration": {
                "title": "Fixture Settings",
                "properties": {
                    "folders": {
                        "title": "Folders",
                        "type": "array",
                        "items": { "type": "string", "format": "directory" },
                        "maxItems": 2,
                        "default": [],
                        "persistence": "beforeApply"
                    },
                    "label": {
                        "title": "Label",
                        "type": "string",
                        "maxLength": 64,
                        "default": "ok",
                        "persistence": "beforeApply"
                    }
                }
            },
            "commands": [{
                "command": "entry", "title": "Fixture", "description": "Settings fixture",
                "action": nanika_protocol::Action::primary(
                    nanika_protocol::COMMAND_EXECUTE_ACTION_ID, "Open"
                )
            }]
        }
    })
    .to_string();
    let runtime = nanika_host::RuntimeService::start(
        &paths,
        &[&manifest],
        &paths.data_root().join("resources")
    )
    .unwrap();
    let lifecycle = Arc::new(ShellLifecycle::default());
    let coordinator =
        SettingsCoordinator::new(Arc::clone(&lifecycle), LocalizationSnapshot::default()).unwrap();
    coordinator.install_runtime(Arc::clone(&runtime));

    assert_eq!(
        coordinator
            .validate_directory_property("invalid id", "folders", false)
            .unwrap_err(),
        nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::DirectorySettingUnavailable
        )
    );
    assert_eq!(
        coordinator
            .validate_directory_value("invalid id", "folders", false, "/tmp")
            .unwrap_err(),
        nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::DirectorySettingUnavailable
        )
    );
    assert!(
        coordinator
            .validate_directory_property("nanika.settingsfixture", "folders", false)
            .is_ok()
    );
    assert_eq!(
        coordinator
            .validate_directory_property("nanika.settingsfixture", "label", false)
            .unwrap_err(),
        nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::DirectorySettingUnavailable
        )
    );
    assert_eq!(
        coordinator
            .validate_directory_property("nanika.settingsfixture", "folders", true)
            .unwrap_err(),
        nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::DirectorySettingUnavailable
        )
    );

    let (received_tx, received_rx) = mpsc::channel();
    coordinator.subscribe(
        9,
        tauri::ipc::Channel::new(move |body| {
            let tauri::ipc::InvokeResponseBody::Json(json) = body else {
                panic!("expected JSON");
            };
            received_tx.send(json).unwrap();
            Ok(())
        })
    );
    let host = HostPreferencesState {
        shortcut_error: None,
        preferences: nanika_config::LauncherPreferences {
            format_version: 1,
            launcher_shortcut: nanika_config::LauncherShortcut::Bound("Alt+Space".into()),
            theme: nanika_config::ThemePreference::System,
            language: LanguagePreference::English,
            hide_on_blur: true
        },
        localization: LocalizationSnapshot::default()
    };
    let navigation = SettingsNavigation {
        revision: 7,
        extension_id: Some("nanika.settingsfixture".into())
    };
    let snapshot = coordinator
        .read_settings(host, navigation.clone(), true)
        .unwrap();
    assert_eq!(snapshot.session_id, 9);
    assert_eq!(snapshot.navigation.revision, 7);
    assert_eq!(
        snapshot.navigation.extension_id.as_deref(),
        Some("nanika.settingsfixture")
    );
    assert!(snapshot.maximized);

    let (update, receipt, operation) = coordinator
        .save_settings(
            super::super::SaveSettingsRequest {
                extension_id: "nanika.settingsfixture".into(),
                key: "label".into(),
                value: serde_json::json!("updated")
            },
            |_| {}
        )
        .unwrap();
    assert!(lifecycle.has_in_flight_work());
    assert!(matches!(
        update.result,
        SettingsSaveResult::Running { progress: None }
    ));
    let _ = coordinator.complete_settings_save(update, receipt);
    drop(operation);
    assert!(!lifecycle.has_in_flight_work());
    let mut events = Vec::new();
    while let Ok(json) = received_rx.recv_timeout(Duration::from_millis(100)) {
        events.push(json);
    }
    assert!(
        events
            .iter()
            .any(|json| json.contains("\"status\":\"running\"")),
        "running update must be delivered"
    );

    coordinator.shutdown();
    coordinator.shutdown();
    drop(runtime);
    let _ = std::fs::remove_dir_all(root);
}
