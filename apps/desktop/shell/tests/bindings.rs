use std::path::Path;

use serde::Serialize;
use ts_rs::{Config, TS};

/// Compile actual Serde output against generated types, not parallel handwritten fixtures.
pub(super) fn write(output: &Path, config: &Config) {
    let mut samples = String::new();
    let mut action = nanika_protocol::Action::primary("open", "Open");
    _sample(&action, config, &mut samples);
    action.icon = Some(nanika_protocol::ActionIcon::FolderOpen);
    action.role = Some(nanika_protocol::ActionRole::Stop);
    action.confirmation_title = Some("Confirm".into());
    _sample(&action, config, &mut samples);
    for tone in [
        nanika_protocol::ViewMetadataTone::Positive,
        nanika_protocol::ViewMetadataTone::Warning,
        nanika_protocol::ViewMetadataTone::Danger,
        nanika_protocol::ViewMetadataTone::Muted
    ] {
        _sample(
            &nanika_protocol::ViewMetadata {
                copyable: None,
                tone: Some(tone),
                title: "Status".into(),
                value: "Ready".into()
            },
            config,
            &mut samples
        );
    }
    _sample(
        &nanika_protocol::ListItem {
            id: "muted".into(),
            title: "Disabled".into(),
            subtitle: None,
            icon: None,
            muted: true,
            actions: Vec::new()
        },
        config,
        &mut samples
    );
    for interrupted in [false, true] {
        _sample(
            &nanika_protocol::ConversationMessage {
                id: "msg-1".into(),
                role: nanika_protocol::ConversationMessageRole::Tool,
                severity: None,
                label: None,
                interrupted,
                explanation: None,
                details: None,
                document: nanika_protocol::TextDocumentIndex::new(
                    "doc-1".into(),
                    "1".into(),
                    "Text"
                )
                .unwrap()
                .document
            },
            config,
            &mut samples
        );
    }
    let mut navigation = crate::launcher::NavigationSnapshot::default();
    _sample(&navigation, config, &mut samples);
    navigation.current = Some(None);
    _sample(&navigation, config, &mut samples);
    for sequence in [Some(std::num::NonZeroU32::new(1).unwrap()), None] {
        navigation.conversation_input = Some(crate::launcher::ConversationInputSnapshot {
            route_id: 1,
            binding: "conversation-binding".into(),
            next_submission: sequence,
            consumed_permissions: vec!["permission-1".into()]
        });
        _sample(&navigation, config, &mut samples);
    }
    navigation.conversation_input = None;
    navigation.current = Some(Some(crate::launcher::ExtensionViewSnapshot {
        resource_scope: Some(nanika_host::ExtensionResourceScope {
            extension_id: "test.extension".into(),
            identity: "a".repeat(64)
        }),
        extension_name: "Test extension".into(),
        extension_icon_url: "icon.png".into(),
        route_id: 1,
        extension_id: "test.extension".into(),
        instance_id: 2,
        generation: 3,
        view_id: "detail".into(),
        revision: 4,
        view: std::sync::Arc::new(nanika_protocol::View::Detail {
            detail: nanika_protocol::DetailView {
                title: None,
                content: nanika_protocol::DetailContent::Text {
                    value: "Text".into(),
                    document: nanika_protocol::TextDocumentIndex::new(
                        "text".into(),
                        "fixture".into(),
                        "Text"
                    )
                    .unwrap()
                    .document,
                    syntax_highlighting: false
                },
                metadata: Vec::new(),
                actions: vec![action]
            }
        })
    }));
    _sample(&navigation, config, &mut samples);
    let mut search = crate::launcher::RootSearchSnapshot {
        localization: Some(Default::default()),
        text_invalidations: Vec::new(),
        navigation,
        session_id: 9_007_199_254_740_991,
        request_id: 1,
        revision: 1,
        query: String::new(),
        result_revision: 1,
        result_offset: 0,
        total_results: 0,
        results: None,
        phase: crate::launcher::SearchPhase::Ready,
        error: None,
        warnings: Vec::new(),
        pending_extensions: Vec::new()
    };
    _sample(&search, config, &mut samples);
    search.results = Some(Vec::new());
    _sample(&search, config, &mut samples);
    for error in [
        nanika_host::ConfigurationSaveError::rejected(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::OperationPending
        )),
        nanika_host::ConfigurationSaveError::unconfirmed(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::ConfigurationUnconfirmed
        )),
        nanika_host::ConfigurationSaveError::SaveFailed {
            detail: "disk full".into()
        },
        nanika_host::ConfigurationSaveError::AppliedButNotSaved {
            detail: "disk full".into()
        },
        nanika_host::ConfigurationSaveError::Unavailable,
        nanika_host::ConfigurationSaveError::UnconfirmedNotSaved {
            cause: Box::new(nanika_host::OperationError::new(
                nanika_host::OperationErrorCode::ConfigurationUnconfirmed
            ))
        },
        nanika_host::ConfigurationSaveError::SavedButNotApplied {
            cause: Box::new(nanika_host::OperationError::with_detail(
                nanika_host::OperationErrorCode::ExtensionIo,
                "permission denied"
            ))
        }
    ] {
        _sample(&error, config, &mut samples);
        let command = crate::settings::SettingsOperationError::Configuration(error.clone());
        _sample(&command, config, &mut samples);
        assert_eq!(
            serde_json::to_value(command).unwrap(),
            serde_json::json!({ "category": "configuration", "error": error })
        );
    }
    let op_error =
        nanika_host::OperationError::new(nanika_host::OperationErrorCode::ActionUnavailable);
    let tagged_op = crate::settings::SettingsOperationError::Operation(op_error.clone());
    _sample(&tagged_op, config, &mut samples);
    assert_eq!(
        serde_json::to_value(tagged_op).unwrap(),
        serde_json::json!({ "category": "operation", "error": op_error })
    );
    for delivery_id in [None, Some(1)] {
        _sample(
            &crate::settings::SettingsEvent::Application {
                delivery_id,
                update: crate::settings::SettingsApplicationUpdate {
                    request_id: 1,
                    extension_id: "test.extension".into(),
                    resource_scope: None,
                    key: "enabled".into(),
                    result: crate::settings::SettingsSaveResult::Completed {
                        outcome: nanika_host::ConfigurationSaveOutcome {
                            revision: 1,
                            values: [(
                                "nested".into(),
                                serde_json::json!([null, true, 1, {"x": "y"}])
                            )]
                            .into(),
                            saved: Default::default(),
                            effective: None,
                            error: None
                        }
                    }
                }
            },
            config,
            &mut samples
        );
    }
    for section in crate::settings::general_settings::sections() {
        for field in &section.fields {
            assert_eq!(serde_json::to_value(field.key).unwrap(), field.key.as_str());
        }
        _sample(&section, config, &mut samples);
    }
    for (status, expected) in [
        (nanika_platform::StartupStatus::Disabled, "disabled"),
        (nanika_platform::StartupStatus::Enabled, "enabled"),
        (
            nanika_platform::StartupStatus::RequiresApproval,
            "requiresApproval"
        ),
        (nanika_platform::StartupStatus::NeedsRepair, "needsRepair"),
        (nanika_platform::StartupStatus::NotFound, "notFound")
    ] {
        assert_eq!(serde_json::to_value(status).unwrap(), expected);
        _sample(&status, config, &mut samples);
    }
    let group_with_icon = nanika_protocol::PresentationGroup {
        id: "model-group".into(),
        title: "Model Group".into(),
        icon: Some(nanika_protocol::ViewItemIcon::Chat)
    };
    _sample(&group_with_icon, config, &mut samples);
    let group_without_icon = nanika_protocol::PresentationGroup {
        id: "plain-group".into(),
        title: "Plain Group".into(),
        icon: None
    };
    _sample(&group_without_icon, config, &mut samples);
    let minimal_select = nanika_protocol::ConversationSelect {
        id: "mode".into(),
        title: "Mode".into(),
        selected_value: "auto".into(),
        options: vec![nanika_protocol::ViewFilterOption {
            value: "auto".into(),
            title: "Auto".into(),
            group: None
        }],
        summary_index: None,
        presentation: None,
        group: None,
        enabled: true
    };
    _sample(&minimal_select, config, &mut samples);
    let conversation_select = nanika_protocol::ConversationSelect {
        id: "model".into(),
        title: "Model".into(),
        selected_value: "m1".into(),
        options: vec![nanika_protocol::ViewFilterOption {
            value: "m1".into(),
            title: "Model 1".into(),
            group: Some("Providers".into())
        }],
        summary_index: Some(0),
        presentation: Some(nanika_protocol::ConversationSelectPresentation::Scale),
        group: Some("model".into()),
        enabled: true
    };
    _sample(&conversation_select, config, &mut samples);
    let permission_option = nanika_protocol::ConversationPermissionOption {
        id: "allow".into(),
        title: "Allow".into(),
        tone: nanika_protocol::ConversationPermissionOptionTone::Allow
    };
    _sample(&permission_option, config, &mut samples);
    let conversation_view = nanika_protocol::ConversationView {
        binding: "conv-1".into(),
        title: "Chat".into(),
        icon: Some(nanika_protocol::ViewItemIcon::Terminal),
        setup: None,
        summary: None,
        metadata: Vec::new(),
        working: false,
        loading: None,
        transcript: nanika_protocol::TranscriptSource {
            id: "t-1".into(),
            revision: 1,
            count: 0
        },
        selects: vec![conversation_select],
        composer: nanika_protocol::ConversationTextInput {
            id: "composer".into(),
            action_id: "send".into(),
            placeholder: "Message".into(),
            completions: Some(vec!["/new".into()]),
            max_chars: nanika_protocol::MAX_COMPOSER_CHARS
        },
        rename: None,
        actions: Vec::new(),
        disabled_reason: None,
        operation: None,
        permissions: vec![nanika_protocol::ConversationPermission {
            id: "perm-1".into(),
            description: "Run command".into(),
            details: None,
            options: vec![permission_option]
        }]
    };
    _sample(&conversation_view, config, &mut samples);
    let setup_plain = nanika_protocol::ViewSetup {
        title: "Start".into(),
        primary_action_id: "start".into(),
        secondary_action_ids: vec!["history".into()],
        recent_loading: Some("Recent".into()),
        recent_section: None
    };
    _sample(&setup_plain, config, &mut samples);
    let setup_with_recent = nanika_protocol::ViewSetup {
        recent_loading: None,
        recent_section: Some(nanika_protocol::ViewSetupSection {
            title: "Recent".into(),
            items: vec![
                nanika_protocol::ViewSetupItem {
                    action_id: "setup-recent-0-0".into(),
                    title: "Fix build failure".into()
                },
                nanika_protocol::ViewSetupItem {
                    action_id: "setup-recent-0-1".into(),
                    title: "Review PR".into()
                },
            ]
        }),
        ..setup_plain
    };
    _sample(&setup_with_recent, config, &mut samples);
    let config_property = nanika_host::ConfigurationProperty {
        title: "Proxy".into(),
        group: Some(group_with_icon),
        description: None,
        default: serde_json::json!(""),
        persistence: nanika_host::ConfigurationPersistence::BeforeApply,
        platforms: Vec::new(),
        order: 1,
        advanced: true,
        placeholder: Some("http://127.0.0.1:8888".into()),
        schema: nanika_host::ConfigurationSchema {
            value_type: nanika_host::ConfigurationValueType::String,
            format: None,
            minimum: None,
            maximum: None,
            multiple_of: None,
            max_length: Some(256),
            max_items: None,
            items: None,
            properties: Default::default(),
            required: Vec::new()
        }
    };
    _sample(&config_property, config, &mut samples);
    let config_property_minimal = nanika_host::ConfigurationProperty {
        placeholder: None,
        group: None,
        ..config_property
    };
    _sample(&config_property_minimal, config, &mut samples);
    let settings_action = nanika_host::SettingsAction {
        action: nanika_protocol::Action::primary("test-proxy", "Test"),
        description: "Test proxy".into(),
        button_label: Some("Test".into()),
        property: Some("proxy".into()),
        success_label: Some("OK".into())
    };
    _sample(&settings_action, config, &mut samples);
    let settings_search_entry = crate::settings::SettingsSearchEntry {
        page_id: "general".into(),
        target: crate::settings::SettingsSearchTarget::Page,
        title: "Proxy".into(),
        page_title: "Chat".into(),
        group_title: Some("Network".into()),
        title_resource_scope: None,
        page_resource_scope: None,
        search_values: Vec::new()
    };
    _sample(&settings_search_entry, config, &mut samples);
    let settings_snapshot = crate::settings::SettingsSnapshot {
        session_id: 1,
        platform: nanika_platform::target_platform(),
        localization: Default::default(),
        navigation: Default::default(),
        lifecycle_revision: 1,
        maximized: false,
        version: "0.1.0",
        resource_origin: crate::resource_protocol::origin().to_owned(),
        general: nanika_config::LauncherPreferences {
            format_version: 1,
            launcher_shortcut: nanika_config::LauncherShortcut::Bound("Alt+Space".into()),
            theme: nanika_config::ThemePreference::System,
            language: nanika_localization::LanguagePreference::System,
            hide_on_blur: true
        },
        shortcut_error: None,
        general_sections: Vec::new(),
        extensions: Vec::new()
    };
    _sample(&settings_snapshot, config, &mut samples);
    // These negative cases ensure the checker is actually using precise wire types.
    samples.push_str(concat!(
        "type HostMessage = import('./generated/LocalizedMessage').LocalizedMessage;\n",
        "({message: 'settings-title'}) satisfies HostMessage;\n",
        "({message: 'settings-search-count', args: {count: 2}}) satisfies HostMessage;\n",
        "({message: 'settings-shortcut-modifiers'}) satisfies HostMessage;\n",
        "// @ts-expect-error IDs come from admitted FTL, not a handwritten registry.\n",
        "({message: 'unknown-message'}) satisfies HostMessage;\n",
        "// @ts-expect-error A required argument object cannot be omitted.\n",
        "({message: 'settings-search-count'}) satisfies HostMessage;\n",
        "// @ts-expect-error Required arguments cannot be omitted.\n",
        "({message: 'settings-search-count', args: {}}) satisfies HostMessage;\n",
        "// @ts-expect-error Arguments are strings or numbers, never arbitrary objects.\n",
        "({message: 'settings-search-count', args: {count: {value: 2}}}) satisfies HostMessage;\n",
        "// @ts-expect-error A parameterless message does not accept arguments.\n",
        "({message: 'settings-title', args: {count: 2}}) satisfies HostMessage;\n",
        "// @ts-expect-error Argument names come from this message's complete contract.\n",
        "({message: 'settings-search-count', args: {count: 2, extra: 1}}) satisfies HostMessage;\n",
        "// @ts-expect-error The caller cannot supply platform.\n",
        "({message: 'settings-shortcut-modifiers', args: {platform: 'windows'}}) satisfies HostMessage;\n",
        "declare const hostMessage: HostMessage;\n",
        "hostMessage satisfies import('./generated/LocalizedText').LocalizedText;\n",
        "// @ts-expect-error An omitted result list is not a nullable list.\n",
        "(null) satisfies import('./generated/RootSearchSnapshot').RootSearchSnapshot['results'];\n",
        "// @ts-expect-error Required nullable fields cannot be omitted.\n",
        "({id: 'open', title: 'Open', style: 'primary', enabled: true, allow_default_execution: true}) satisfies import('./generated/Action').Action;\n",
        "type CommandContract = import('./generated/CommandContract').CommandContract;\n",
        "({ args: { sessionId: 1, revision: 2 }, result: undefined as void }) satisfies Pick<CommandContract['acknowledge_search'], 'args' | 'result'>;\n",
        "// @ts-expect-error JSON numbers are not JavaScript bigint.\n",
        "(1n) satisfies import('./generated/ApplicationSnapshot').ApplicationSnapshot['sessionId'];\n",
        "// @ts-expect-error Optional icon omits key and never accepts null.\n",
        "(null) satisfies import('./generated/PresentationGroup').PresentationGroup['icon'];\n",
        "// @ts-expect-error Optional placeholder omits key and never accepts null.\n",
        "(null) satisfies import('./generated/ConfigurationProperty').ConfigurationProperty['placeholder'];\n",
        "// @ts-expect-error Optional recentLoading omits key and never accepts null.\n",
        "(null) satisfies import('./generated/ViewSetup').ViewSetup['recentLoading'];\n",
        "// @ts-expect-error Optional recentSection omits key and never accepts null.\n",
        "(null) satisfies import('./generated/ViewSetup').ViewSetup['recentSection'];\n",
    ));
    std::fs::write(output, samples).expect("write serialization contract samples");
}

fn _sample<T: Serialize + TS + 'static>(value: &T, config: &Config, output: &mut String) {
    T::export_all(config).expect("export sample type");
    let name = T::name(config);
    let json = serde_json::to_string(value).expect("serialize sample");
    output.push_str(&format!(
        "({json}) satisfies import('./generated/{name}').{name};\n"
    ));
}
