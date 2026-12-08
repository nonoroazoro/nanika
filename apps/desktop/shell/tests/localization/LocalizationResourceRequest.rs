use nanika_host::{OperationError, OperationErrorCode as Code};

use super::LocalizationResourceRequest;

#[test]
fn resource_reads_require_the_current_session_on_the_requested_surface() {
    let scope = nanika_host::ExtensionResourceScope {
        extension_id: "com.example.extension".into(),
        identity: "a".repeat(64)
    };
    let launcher_session_id = 11_u64;
    let launcher_auth = |session_id: u64| {
        if session_id == launcher_session_id {
            Ok(())
        } else {
            Err(OperationError::new(Code::SessionUnavailable))
        }
    };
    let request = LocalizationResourceRequest::Settings {
        session_id: 0,
        scope: scope.clone()
    };
    assert!(
        request
            .authorize_session_ids(Some(0), launcher_auth)
            .is_err()
    );
    for session_id in [0, 11, 13] {
        let request = LocalizationResourceRequest::Settings {
            session_id,
            scope: scope.clone()
        };
        assert!(
            request
                .authorize_session_ids(Some(12), launcher_auth)
                .is_err()
        );
    }
    let request = LocalizationResourceRequest::Settings {
        session_id: 12,
        scope: scope.clone()
    };
    assert!(
        request
            .authorize_session_ids(Some(12), |_| Err(OperationError::new(
                Code::SessionUnavailable
            )))
            .is_ok()
    );
    assert!(
        request
            .authorize_session_ids(Some(13), launcher_auth)
            .is_err()
    );
    let request = LocalizationResourceRequest::Launcher {
        session_id: 11,
        instance_id: 1,
        scope
    };
    assert_eq!(
        request
            .authorize_session_ids(Some(12), |_| Err(OperationError::new(
                Code::SessionUnavailable
            )))
            .err(),
        Some(OperationError::new(Code::SessionUnavailable))
    );
    assert!(request.authorize_session_ids(None, launcher_auth).is_ok());
    assert!(
        request
            .authorize_session_ids(None, |_| Err(OperationError::with_detail(
                Code::SessionUnavailable,
                "Transport failed"
            )))
            .is_err()
    );
}

#[test]
fn resource_wire_contract_rejects_paths_extra_authority_and_missing_instance() {
    let settings = serde_json::json!({
        "surface":"settings", "sessionId":1,
        "scope":{"extensionId":"com.example.extension", "identity":"a".repeat(64)}
    });
    assert!(serde_json::from_value::<LocalizationResourceRequest>(settings.clone()).is_ok());
    for field in ["path", "namespace", "instanceId"] {
        let mut invalid = settings.clone();
        invalid[field] = serde_json::json!("unexpected");
        assert!(serde_json::from_value::<LocalizationResourceRequest>(invalid).is_err());
    }
    let mut launcher = settings;
    launcher["surface"] = serde_json::json!("launcher");
    assert!(serde_json::from_value::<LocalizationResourceRequest>(launcher.clone()).is_err());
    launcher["instanceId"] = serde_json::json!(2);
    assert!(serde_json::from_value::<LocalizationResourceRequest>(launcher.clone()).is_ok());
    launcher["scope"]["path"] = serde_json::json!("../outside.ftl");
    assert!(serde_json::from_value::<LocalizationResourceRequest>(launcher).is_err());
}
