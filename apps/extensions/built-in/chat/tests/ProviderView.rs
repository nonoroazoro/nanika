use super::ProviderView;
use nanika_extension_chat::{Provider, ProviderDetection, ProviderInstallation};
use nanika_protocol::{DetailContent, ListLayout, TextRead, View};

#[test]
fn provider_details_follow_selection_and_revoke_foreign_text_reads() {
    let mut providers = ProviderView {
        installations: [Provider::Codex, Provider::Claude]
            .into_iter()
            .map(|provider| ProviderInstallation {
                provider,
                executable: None,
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
    assert!(list.sections[0].items[1].actions.is_empty());
    let DetailContent::Text {
        document, value, ..
    } = list.detail.unwrap().content
    else {
        panic!()
    };
    assert_eq!(value, "Codex");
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
fn only_detected_providers_are_published_and_rechecks_keep_their_confirmed_status() {
    let providers = ProviderView {
        scanning: true,
        installations: vec![
            ProviderInstallation {
                provider: Provider::Codex,
                executable: None,
                detection: ProviderDetection::Detected {
                    version: "0.166.0".into()
                }
            },
            ProviderInstallation {
                provider: Provider::Claude,
                executable: None,
                detection: ProviderDetection::NotInstalled
            },
            ProviderInstallation {
                provider: Provider::Grok,
                executable: None,
                detection: ProviderDetection::TimedOut
            },
            ProviderInstallation {
                provider: Provider::Cursor,
                executable: None,
                detection: ProviderDetection::Disabled
            },
        ],
        ..Default::default()
    };
    let view = providers.publication();
    view.validate().unwrap();
    let View::List { list } = view else { panic!() };
    assert_eq!(list.total(), 1);
    let item = &list.sections[0].items[0];
    assert_eq!(item.id, "codex");
    assert_eq!(item.subtitle, Some("0.166.0".into()));
    assert_eq!(
        list.empty_loading,
        Some(nanika_protocol::message("provider-scanning", []))
    );
    assert!(item.actions[0].enabled);
    assert_eq!(list.selection.unwrap().item.id, "codex");
    let settled = ProviderView {
        scanning: false,
        ..providers
    };
    let View::List { list } = settled.publication() else {
        panic!()
    };
    assert!(list.empty_loading.is_none());
    assert_eq!(list.total(), 1);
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
