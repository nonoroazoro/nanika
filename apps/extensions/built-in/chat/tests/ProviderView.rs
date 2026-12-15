use super::ProviderView;
use nanika_extension_chat::{Provider, ProviderDetection, ProviderInstallation};
use nanika_protocol::{
    DetailContent, ListLayout, TextRead, View, ViewMetadataTone, ViewMetadataValue
};
use std::path::PathBuf;

#[test]
fn provider_details_follow_selection_and_revoke_foreign_text_reads() {
    let mut providers = ProviderView {
        installations: [Provider::Codex, Provider::Claude]
            .into_iter()
            .map(|provider| ProviderInstallation {
                provider,
                executable: None,
                configured_path: None,
                detection: ProviderDetection::Detected {
                    version: "1.2.3".into()
                }
            })
            .collect(),
        revision: 1,
        collection: 1,
        ..Default::default()
    };
    let view = providers.publication();
    view.validate().unwrap();
    let View::List { list } = view else { panic!() };
    assert_eq!(list.layout, ListLayout::Split);
    assert_eq!(list.sections[0].items[0].actions[0].id, "chat");
    assert_eq!(list.sections[0].items[1].actions[0].id, "chat");
    let detail = list.detail.unwrap();
    let DetailContent::Text {
        document, value, ..
    } = detail.content
    else {
        panic!()
    };
    assert_eq!(value, "Codex");
    assert_eq!(
        detail.metadata.last().unwrap().tone,
        Some(ViewMetadataTone::Positive)
    );
    let read = TextRead {
        document_id: document.id,
        revision: document.revision,
        index: 0
    };
    assert_eq!(providers.read(&read).unwrap().value, "Codex");
    providers.selected = Some("claude".into());
    providers.revision += 1;
    assert!(providers.read(&read).is_none());
    providers.publication().validate().unwrap();
}

#[test]
fn all_checked_providers_render_sorted_tiers_muted_states_and_honest_details() {
    let mut providers = ProviderView {
        scanning: true,
        installations: vec![
            ProviderInstallation {
                provider: Provider::Codex,
                executable: None,
                configured_path: None,
                detection: ProviderDetection::Disabled
            },
            ProviderInstallation {
                provider: Provider::Claude,
                executable: None,
                configured_path: Some(PathBuf::from("/custom/missing/claude")),
                detection: ProviderDetection::InvalidOverride("missing".into())
            },
            ProviderInstallation {
                provider: Provider::Antigravity,
                executable: None,
                configured_path: None,
                detection: ProviderDetection::Detected {
                    version: "0.166.0".into()
                }
            },
        ],
        ..Default::default()
    };
    let view = providers.publication();
    view.validate().unwrap();
    let View::List { list } = view else { panic!() };
    assert_eq!(list.total(), 3);
    assert_eq!(
        list.empty_loading,
        Some(nanika_protocol::message("provider-scanning", []))
    );
    // Sorted: Ready (Antigravity) -> Issue (Claude) -> Muted/Unavailable (Codex)
    let items = &list.sections[0].items;
    assert_eq!(items[0].id, "antigravity");
    assert_eq!(items[0].subtitle, Some("0.166.0".into()));
    assert!(!items[0].muted);
    assert!(items[0].actions[0].enabled);

    assert_eq!(items[1].id, "claude");
    assert_eq!(
        items[1].subtitle,
        Some(nanika_protocol::message(
            "provider-subtitle-invalid-override",
            []
        ))
    );
    assert!(!items[1].muted);
    assert!(items[1].actions.is_empty());

    assert_eq!(items[2].id, "codex");
    assert_eq!(
        items[2].subtitle,
        Some(nanika_protocol::message("provider-subtitle-disabled", []))
    );
    assert!(items[2].muted);
    assert!(items[2].actions.is_empty());

    // Issue item detail shows configured path + Danger tone, omits version
    providers.selected = Some("claude".into());
    let View::List { list } = providers.publication() else {
        panic!()
    };
    let issue_detail = list.detail.unwrap();
    assert_eq!(issue_detail.metadata.len(), 2);
    assert_eq!(
        issue_detail.metadata[0].title,
        nanika_protocol::message("provider-command", [])
    );
    assert_eq!(
        issue_detail.metadata[0].value,
        ViewMetadataValue::Text("/custom/missing/claude".into())
    );
    assert_eq!(
        issue_detail.metadata[1].tone,
        Some(ViewMetadataTone::Danger)
    );

    // Muted unavailable item detail omits command & version completely
    providers.selected = Some("codex".into());
    let View::List { list } = providers.publication() else {
        panic!()
    };
    let muted_detail = list.detail.unwrap();
    assert_eq!(muted_detail.metadata.len(), 1);
    assert_eq!(
        muted_detail.metadata[0].title,
        nanika_protocol::message("provider-status", [])
    );
    assert_eq!(muted_detail.metadata[0].tone, Some(ViewMetadataTone::Muted));

    providers.scanning = false;
    let View::List { list } = providers.publication() else {
        panic!()
    };
    assert!(list.empty_loading.is_none());
    assert_eq!(list.total(), 3);
}

#[test]
fn no_detected_provider_has_no_placeholder_rows_selection_or_detail() {
    for scanning in [true, false] {
        let providers = ProviderView {
            scanning,
            ..Default::default()
        };
        let view = providers.publication();
        view.validate().unwrap();
        let View::List { list } = view else { panic!() };
        assert_eq!(list.total(), 0);
        assert_eq!(list.layout, ListLayout::Plain);
        assert!(list.selection.is_none());
        assert!(list.detail.is_none());
        if scanning {
            assert!(list.empty_loading.is_some());
            assert!(list.empty_configuration.is_none());
        } else {
            assert!(list.empty_loading.is_none());
            let configuration = list.empty_configuration.unwrap();
            assert!(configuration.directory_key.is_none());
            assert_eq!(
                configuration.title,
                nanika_protocol::message("action-open-settings", [])
            );
            assert_eq!(
                list.empty_title,
                nanika_protocol::message("provider-none", [])
            );
        }
    }
}

#[test]
fn discovery_failure_surfaces_when_no_installations_are_available_and_metadata_is_sanitized() {
    let providers = ProviderView {
        failure: true,
        ..Default::default()
    };
    let View::List { list } = providers.publication() else {
        panic!()
    };
    assert_eq!(
        list.empty_title,
        nanika_protocol::message("provider-discovery-failed", [])
    );

    let sanitized = ProviderView {
        installations: vec![ProviderInstallation {
            provider: Provider::Claude,
            executable: None,
            configured_path: Some(PathBuf::from(format!("/bin/claude\n{}", "x".repeat(2_200)))),
            detection: ProviderDetection::Detected {
                version: format!("1.0.0\t{}", "v".repeat(2_200))
            }
        }],
        ..Default::default()
    };
    let view = sanitized.publication();
    view.validate().unwrap();
    let View::List { list } = view else { panic!() };
    let detail = list.detail.unwrap();
    for entry in &detail.metadata {
        if let ViewMetadataValue::Text(nanika_protocol::LocalizedText::Literal(text)) = &entry.value
        {
            assert!(!text.chars().any(char::is_control));
            assert!(text.chars().count() <= 2_048);
        }
    }
}
