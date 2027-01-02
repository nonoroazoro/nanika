use std::collections::BTreeSet;
use std::path::Path;

use ts_rs::{Config, TS};

#[path = "../tests/bindings.rs"]
mod contracts;

#[path = "../tests/locale_matching.rs"]
mod locale_matching;

/// Explicit tooling entry point. Ordinary tests never rewrite frontend sources.
#[test]
#[ignore = "run through bun run types:update or just check"]
fn export() {
    let output =
        std::env::var_os("NANIKA_TYPES_OUTPUT").expect("tooling must supply an output directory");
    // Match JSON numbers used by the existing IPC contract, not JavaScript bigint.
    let config = Config::new().with_large_int("number").with_out_dir(output);
    locale_matching::write(&config.out_dir().join("locale-matching.ts"));
    nanika_localization::PreparedResources::export_all(&config).expect("export PreparedResources");
    nanika_protocol::LocalizedText::export_all(&config).expect("export LocalizedText");
    nanika_protocol::ConversationPromptPart::export_all(&config)
        .expect("export ConversationPromptPart");
    nanika_localization::SupportedLocale::export_all(&config).expect("export SupportedLocale");
    nanika_localization::LanguagePreference::export_all(&config)
        .expect("export LanguagePreference");
    nanika_localization::LocalizationResources::export_all(&config)
        .expect("export LocalizationResources");
    nanika_localization::MessageContract::export_all(&config).expect("export MessageContract");
    std::fs::write(config.out_dir().join("localization-limits.ts"), format!(
        "// Generated from Rust localization bounds.\nexport const MAX_LIFECYCLE_DIAGNOSTIC_BYTES = {};\nexport const MAX_ERROR_MESSAGE_CHARS = {};\nexport const MAX_ERROR_DETAIL_BYTES = {};\nexport const MAX_MESSAGE_ID_BYTES = {};\nexport const MAX_MESSAGE_ARGUMENTS = {};\nexport const MAX_MESSAGE_ARGUMENT_BYTES = {};\nexport const MAX_EXPANDED_BYTES = {};\nexport const MAX_RESOURCE_BYTES = {};\nexport const MAX_LOCALE_BYTES = {};\nexport const MAX_LOCALE_RESOURCES = {};\nexport const MAX_CACHED_RESOURCE_SETS = {};\nexport const MAX_RESOURCE_LOADS = {};\n",
        nanika_host::MAX_LIFECYCLE_DIAGNOSTIC_BYTES,
        nanika_protocol::MAX_ERROR_MESSAGE_CHARS,
        nanika_protocol::MAX_ERROR_DETAIL_BYTES,
        nanika_protocol::MAX_MESSAGE_ID_BYTES,
        nanika_protocol::MAX_MESSAGE_ARGUMENTS,
        nanika_protocol::MAX_MESSAGE_ARGUMENT_BYTES,
        nanika_localization::MAX_EXPANDED_BYTES,
        nanika_localization::MAX_RESOURCE_BYTES,
        nanika_localization::MAX_LOCALE_BYTES,
        nanika_localization::MAX_LOCALE_RESOURCES,
        nanika_localization::MAX_CACHED_RESOURCE_SETS,
        nanika_localization::MAX_RESOURCE_LOADS
    )).expect("export localization limits");
    std::fs::write(
        config.out_dir().join("host-resources.ts"),
        format!(
            "// Generated from the validated host FTL resources.\nimport type {{ PreparedResources }} from \"./PreparedResources\";\nexport const hostResources: PreparedResources = {};\n",
            serde_json::to_string(
                &crate::localization::host_resources::resources()
                    .expect("validate host FTL")
                    .prepared()
            )
            .expect("serialize host resources")
        )
    )
    .expect("export host resources");
    std::fs::write(
        config.out_dir().join("LocalizedMessage.ts"),
        nanika_localization::typescript_message_type(
            crate::localization::host_resources::resources().expect("validate host FTL")
        )
    )
    .expect("export host message types");

    crate::launcher::ApplicationSnapshot::export_all(&config).expect("export ApplicationSnapshot");
    crate::launcher::RootSearchSnapshot::export_all(&config).expect("export RootSearchSnapshot");
    crate::launcher::PublishQueryRequest::export_all(&config).expect("export PublishQueryRequest");
    crate::launcher::InvokeCandidateRequest::export_all(&config)
        .expect("export InvokeCandidateRequest");
    crate::launcher::ReadResultsRequest::export_all(&config).expect("export ReadResultsRequest");
    crate::launcher::ReadTextRequest::export_all(&config).expect("export ReadTextRequest");
    nanika_protocol::SourceChunk::export_all(&config).expect("export SourceChunk");
    nanika_protocol::TextChunk::export_all(&config).expect("export TextChunk");
    nanika_host::OperationError::export_all(&config).expect("export OperationError");
    crate::launcher::ConfigurationMenuRequest::export_all(&config)
        .expect("export ConfigurationMenuRequest");
    crate::localization::LocalizationResourceRequest::export_all(&config)
        .expect("export LocalizationResourceRequest");
    crate::launcher::ConfigurationMenuOperation::export_all(&config)
        .expect("export ConfigurationMenuOperation");
    nanika_host::ConfigurationMenu::export_all(&config).expect("export ConfigurationMenu");
    crate::launcher::ContextMenuRequest::export_all(&config).expect("export ContextMenuRequest");
    crate::launcher::ViewEventRequest::export_all(&config).expect("export ViewEventRequest");
    crate::launcher::ViewEventReceipt::export_all(&config).expect("export ViewEventReceipt");
    crate::launcher::OpenLocalFileRequest::export_all(&config)
        .expect("export OpenLocalFileRequest");
    crate::launcher::PickComposerFilesRequest::export_all(&config)
        .expect("export PickComposerFilesRequest");
    crate::launcher::ComposerDropEvent::export_all(&config).expect("export ComposerDropEvent");
    crate::window::OnboardingSnapshot::export_all(&config).expect("export OnboardingSnapshot");
    crate::settings::SettingsSnapshot::export_all(&config).expect("export SettingsSnapshot");
    crate::settings::SettingsEvent::export_all(&config).expect("export SettingsEvent");
    crate::settings::SettingsActionRequest::export_all(&config)
        .expect("export SettingsActionRequest");
    crate::settings::SettingsOperationError::export_all(&config)
        .expect("export SettingsOperationError");
    crate::settings::SaveCommandPreferenceRequest::export_all(&config)
        .expect("export SaveCommandPreferenceRequest");
    nanika_host::RuntimeExtensionCommand::export_all(&config)
        .expect("export RuntimeExtensionCommand");
    crate::settings::SaveSettingsRequest::export_all(&config).expect("export SaveSettingsRequest");
    crate::window::SettingsWindowAction::export_all(&config).expect("export SettingsWindowAction");
    crate::settings::SettingsSearchEntry::export_all(&config).expect("export SettingsSearchEntry");
    crate::settings::HostSettingsChange::export_all(&config).expect("export HostSettingsChange");
    nanika_platform::StartupStatus::export_all(&config).expect("export StartupStatus");
    nanika_host::ConfigurationSaveOutcome::export_all(&config)
        .expect("export ConfigurationSaveOutcome");
    crate::settings::SettingsWriteResult::<nanika_config::LauncherPreferences>::export_all(&config)
        .expect("export SettingsWriteResult");
    std::fs::write(config.out_dir().join("limits.ts"), format!(
        "// Generated from Rust boundary constants.\nexport const DETAIL_TEXT_BATCH_CHARS = {};\nexport const MAX_DETAIL_TEXT_CHUNKS = {};\nexport const MAX_CONFIGURATION_STRING_BYTES = {};\nexport const MAX_VIEW_SEARCH_CHARS = {};\nexport const MAX_CONVERSATION_ATTACHMENT_CHARS = {};\n",
        nanika_protocol::DETAIL_TEXT_BATCH_CHARS,
        nanika_protocol::MAX_DETAIL_TEXT_CHUNKS,
        nanika_host::MAX_CONFIGURATION_STRING_BYTES,
        nanika_protocol::MAX_VIEW_SEARCH_CHARS,
        nanika_protocol::MAX_CONVERSATION_ATTACHMENT_CHARS
    )).expect("export boundary limits");
    _write_command_contract(&config, &config.out_dir().join("CommandContract.ts"));
    _write_isolation_script(
        &config
            .out_dir()
            .parent()
            .unwrap()
            .join("isolation-index.js")
    );
    contracts::write(
        &config.out_dir().parent().unwrap().join("contracts.ts"),
        &config
    );
}

trait _ContractType {
    fn ts_type(config: &Config) -> String;
}

impl _ContractType for () {
    fn ts_type(_: &Config) -> String {
        "void".to_owned()
    }
}

impl _ContractType for bool {
    fn ts_type(_: &Config) -> String {
        "boolean".to_owned()
    }
}

impl _ContractType for u64 {
    fn ts_type(_: &Config) -> String {
        "number".to_owned()
    }
}

impl _ContractType for String {
    fn ts_type(_: &Config) -> String {
        "string".to_owned()
    }
}

impl _ContractType for tauri::ipc::Response {
    fn ts_type(config: &Config) -> String {
        // `read_localization_resources` serializes `PreparedResources` JSON directly into `Response`.
        nanika_localization::PreparedResources::name(config)
    }
}

struct _SettingsEventChannel;

impl _ContractType for _SettingsEventChannel {
    fn ts_type(config: &Config) -> String {
        format!(
            "CommandChannel<{}> | null",
            crate::settings::SettingsEvent::name(config)
        )
    }
}

impl<T: _ContractType> _ContractType for Vec<T> {
    fn ts_type(config: &Config) -> String {
        format!("Array<{}>", T::ts_type(config))
    }
}

impl<T: _ContractType> _ContractType for Option<T> {
    fn ts_type(config: &Config) -> String {
        format!("{} | null", T::ts_type(config))
    }
}

impl<T: _ContractType> _ContractType for std::collections::BTreeMap<String, T> {
    fn ts_type(config: &Config) -> String {
        format!("Record<string, {}>", T::ts_type(config))
    }
}

impl<T: _ContractType> _ContractType for tauri::ipc::Channel<T> {
    fn ts_type(config: &Config) -> String {
        format!("CommandChannel<{}>", T::ts_type(config))
    }
}

macro_rules! impl_dto_contract {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl _ContractType for $ty {
                fn ts_type(config: &Config) -> String {
                    <$ty as TS>::name(config)
                }
            }
        )+
    };
}

impl_dto_contract!(
    nanika_protocol::Action,
    crate::launcher::ApplicationSnapshot,
    crate::launcher::ComposerDropEvent,
    nanika_host::ConfigurationMenu,
    crate::launcher::ConfigurationMenuOperation,
    crate::launcher::ConfigurationMenuRequest,
    crate::launcher::ContextMenuRequest,
    nanika_protocol::ConversationPromptPart,
    crate::settings::HostSettingsChange,
    crate::launcher::InvokeCandidateRequest,
    nanika_host::LifecycleFailure,
    crate::localization::LocalizationResourceRequest,
    crate::launcher::OpenLocalFileRequest,
    crate::launcher::PickComposerFilesRequest,
    crate::launcher::PublishQueryRequest,
    crate::launcher::ReadResultsRequest,
    crate::launcher::ReadTextRequest,
    crate::launcher::RootSearchSnapshot,
    nanika_host::RuntimeExtensionCommand,
    crate::settings::SaveCommandPreferenceRequest,
    crate::settings::SaveSettingsRequest,
    crate::settings::SettingsActionRequest,
    crate::settings::SettingsApplicationUpdate,
    crate::settings::SettingsSearchEntry,
    crate::window::OnboardingSnapshot,
    crate::settings::SettingsSnapshot,
    crate::window::SettingsWindowAction,
    crate::settings::SettingsWriteResult<nanika_config::LauncherPreferences>,
    nanika_protocol::SourceChunk,
    nanika_platform::StartupStatus,
    crate::launcher::ViewEventReceipt,
    crate::launcher::ViewEventRequest
);

fn _snake_to_camel(name: &str) -> String {
    let mut camel = String::with_capacity(name.len());
    let mut upper = false;
    for ch in name.chars() {
        if ch == '_' {
            upper = true;
        } else if upper {
            camel.extend(ch.to_uppercase());
            upper = false;
        } else {
            camel.push(ch);
        }
    }
    camel
}

macro_rules! define_command_contracts {
    (
        $(
            $mode:ident $cmd:ident (
                $(@state $state_arg:ident : $state_ty:ty,)?
                $($arg:ident : $arg_rust:ty => $arg_ts:ty),* $(,)?
            ) -> Result<$ret:ty, $err:ty>
        ),+ $(,)?
    ) => {
        #[allow(dead_code)]
        mod _signature_checks {
            $(
                define_command_contracts!(@check $mode $cmd (
                    $(@state $state_arg : $state_ty,)?
                    $($arg : $arg_rust),*
                ) -> Result<$ret, $err>);
            )+
        }

        fn _command_specs(config: &Config) -> Vec<(&'static str, String)> {
            vec![
                $(
                    (
                        stringify!($cmd),
                        {
                            #[allow(unused_mut)]
                            let mut fields: Vec<String> = Vec::new();
                            $(
                                fields.push(format!(
                                    "{}: {}",
                                    _snake_to_camel(stringify!($arg)),
                                    <$arg_ts as _ContractType>::ts_type(config)
                                ));
                            )*
                            let args = if fields.is_empty() {
                                "Record<string, never>".to_owned()
                            } else {
                                format!("{{ {} }}", fields.join("; "))
                            };
                            let result = <$ret as _ContractType>::ts_type(config);
                            format!("{{ args: {args}; result: {result} }}")
                        }
                    ),
                )+
            ]
        }

        fn _expected_command_arg_names() -> std::collections::BTreeMap<&'static str, Vec<String>> {
            let mut map = std::collections::BTreeMap::new();
            $(
                map.insert(
                    stringify!($cmd),
                    vec![$(_snake_to_camel(stringify!($arg))),*]
                );
            )+
            map
        }
    };
    (@check sync $cmd:ident ($($arg:ident : $ty:ty),*) -> Result<$ret:ty, $err:ty>) => {
        fn $cmd(window: tauri::WebviewWindow, $($arg: $ty),*) {
            let _: Result<$ret, $err> = crate::ipc::commands::$cmd(window, $($arg),*);
        }
    };
    (@check async $cmd:ident (@state $state_arg:ident : $state_ty:ty, $($arg:ident : $ty:ty),*) -> Result<$ret:ty, $err:ty>) => {
        async fn $cmd(window: tauri::WebviewWindow, $state_arg: $state_ty, $($arg: $ty),*) {
            let _: Result<$ret, $err> = crate::ipc::commands::$cmd(window, $state_arg, $($arg),*).await;
        }
    };
    (@check async $cmd:ident ($($arg:ident : $ty:ty),*) -> Result<$ret:ty, $err:ty>) => {
        async fn $cmd(window: tauri::WebviewWindow, $($arg: $ty),*) {
            let _: Result<$ret, $err> = crate::ipc::commands::$cmd(window, $($arg),*).await;
        }
    };
}

define_command_contracts!(
    async acknowledge_search(
        @state state: tauri::State<'_, crate::DesktopState>,
        session_id: u64 => u64,
        revision: u64 => u64
    ) -> Result<(), nanika_host::OperationError>,
    sync acknowledge_settings_delivery(
        delivery_id: u64 => u64
    ) -> Result<(), nanika_host::OperationError>,
    sync cancel_onboarding() -> Result<(), nanika_host::OperationError>,
    async close_session(
        @state state: tauri::State<'_, crate::DesktopState>,
        session_id: u64 => u64
    ) -> Result<(), nanika_host::OperationError>,
    async complete_onboarding(
        shortcut: Option<String> => Option<String>
    ) -> Result<(), crate::settings::HostSettingsFailure>,
    sync dismiss_launcher() -> Result<(), nanika_host::OperationError>,
    async invoke_candidate(
        request: crate::launcher::InvokeCandidateRequest => crate::launcher::InvokeCandidateRequest
    ) -> Result<u64, nanika_host::OperationError>,
    async invoke_configuration_menu(
        request: crate::launcher::ConfigurationMenuRequest => crate::launcher::ConfigurationMenuRequest,
        operation: crate::launcher::ConfigurationMenuOperation => crate::launcher::ConfigurationMenuOperation
    ) -> Result<(), crate::settings::SettingsOperationError>,
    async invoke_context_menu(
        request: crate::launcher::ContextMenuRequest => crate::launcher::ContextMenuRequest,
        action_id: String => String,
        confirmed: bool => bool,
        disable_confirmation: Option<bool> => Option<bool>
    ) -> Result<Option<crate::launcher::ViewEventReceipt>, nanika_host::OperationError>,
    async invoke_settings_action(
        request: crate::settings::SettingsActionRequest => crate::settings::SettingsActionRequest
    ) -> Result<(), nanika_host::OperationError>,
    async open_local_file(
        request: crate::launcher::OpenLocalFileRequest => crate::launcher::OpenLocalFileRequest
    ) -> Result<(), nanika_host::OperationError>,
    async open_session(
        @state state: tauri::State<'_, crate::DesktopState>,
        updates: tauri::ipc::Channel<crate::launcher::RootSearchSnapshot> => tauri::ipc::Channel<crate::launcher::RootSearchSnapshot>,
        composer_drops: tauri::ipc::Channel<crate::launcher::ComposerDropEvent> => tauri::ipc::Channel<crate::launcher::ComposerDropEvent>
    ) -> Result<crate::launcher::ApplicationSnapshot, nanika_host::OperationError>,
    async open_settings(
        extension_id: Option<String> => Option<String>
    ) -> Result<(), nanika_host::OperationError>,
    async pick_composer_files(
        request: crate::launcher::PickComposerFilesRequest => crate::launcher::PickComposerFilesRequest
    ) -> Result<Vec<nanika_protocol::ConversationPromptPart>, nanika_host::OperationError>,
    async pick_settings_directory(
        extension_id: String => String,
        key: String => String
    ) -> Result<Option<String>, nanika_host::OperationError>,
    sync present_onboarding() -> Result<(), nanika_host::OperationError>,
    async publish_query(
        @state state: tauri::State<'_, crate::DesktopState>,
        request: crate::launcher::PublishQueryRequest => crate::launcher::PublishQueryRequest
    ) -> Result<(), nanika_host::OperationError>,
    async read_configuration_menu(
        request: crate::launcher::ConfigurationMenuRequest => crate::launcher::ConfigurationMenuRequest
    ) -> Result<nanika_host::ConfigurationMenu, nanika_host::OperationError>,
    sync read_context_menu(
        request: crate::launcher::ContextMenuRequest => crate::launcher::ContextMenuRequest
    ) -> Result<Vec<nanika_protocol::Action>, nanika_host::OperationError>,
    sync read_keyboard_layout() -> Result<std::collections::BTreeMap<String, String>, nanika_host::OperationError>,
    async read_localization_resources(
        request: crate::localization::LocalizationResourceRequest => crate::localization::LocalizationResourceRequest
    ) -> Result<tauri::ipc::Response, nanika_host::OperationError>,
    sync read_onboarding() -> Result<crate::window::OnboardingSnapshot, nanika_host::OperationError>,
    async read_results(
        @state state: tauri::State<'_, crate::DesktopState>,
        request: crate::launcher::ReadResultsRequest => crate::launcher::ReadResultsRequest
    ) -> Result<(), nanika_host::OperationError>,
    async read_settings(
        updates: Option<tauri::ipc::JavaScriptChannelId> => _SettingsEventChannel
    ) -> Result<crate::settings::SettingsSnapshot, nanika_host::OperationError>,
    async read_startup() -> Result<nanika_platform::StartupStatus, nanika_host::OperationError>,
    sync read_startup_diagnostic(
        session_id: u64 => u64
    ) -> Result<nanika_host::LifecycleFailure, nanika_host::OperationError>,
    async read_text(
        request: crate::launcher::ReadTextRequest => crate::launcher::ReadTextRequest
    ) -> Result<nanika_protocol::SourceChunk, nanika_host::OperationError>,
    async save_command_preference(
        request: crate::settings::SaveCommandPreferenceRequest => crate::settings::SaveCommandPreferenceRequest
    ) -> Result<nanika_host::RuntimeExtensionCommand, nanika_host::OperationError>,
    async save_host_settings(
        request: crate::settings::HostSettingsChange => crate::settings::HostSettingsChange
    ) -> Result<crate::settings::SettingsWriteResult<nanika_config::LauncherPreferences>, crate::settings::HostSettingsFailure>,
    async save_settings(
        request: crate::settings::SaveSettingsRequest => crate::settings::SaveSettingsRequest
    ) -> Result<crate::settings::SettingsApplicationUpdate, nanika_host::ConfigurationSaveError>,
    async search_settings(
        query: String => String,
        results: tauri::ipc::Channel<Vec<crate::settings::SettingsSearchEntry>> => tauri::ipc::Channel<Vec<crate::settings::SettingsSearchEntry>>
    ) -> Result<(), nanika_host::OperationError>,
    async set_extension_enabled(
        extension_id: String => String,
        enabled: bool => bool
    ) -> Result<(), nanika_host::LifecycleFailure>,
    sync set_shortcut_recording(
        recording: bool => bool
    ) -> Result<bool, nanika_host::OperationError>,
    async set_startup(
        enabled: bool => bool
    ) -> Result<nanika_platform::StartupStatus, nanika_host::OperationError>,
    sync settings_ready() -> Result<bool, nanika_host::OperationError>,
    sync settings_window_action(
        action: crate::window::SettingsWindowAction => crate::window::SettingsWindowAction
    ) -> Result<(), nanika_host::OperationError>,
    async view_event(
        request: crate::launcher::ViewEventRequest => crate::launcher::ViewEventRequest
    ) -> Result<crate::launcher::ViewEventReceipt, nanika_host::OperationError>
);

include!("ipc/isolation_script.rs");

fn _verify_commands_rs_param_names() {
    let source = include_str!("ipc/commands.rs");
    let expected = _expected_command_arg_names();
    let mut parsed = std::collections::BTreeMap::new();
    let mut offset = 0usize;
    while let Some(rel) = source[offset..].find("#[tauri::command") {
        let attr_start = offset + rel;
        let line_start = source[..attr_start].rfind('\n').map_or(0, |idx| idx + 1);
        if source[line_start..attr_start].trim().starts_with("//") {
            offset = attr_start + "#[tauri::command".len();
            continue;
        }
        let attr_end = _scan_balanced(&source[attr_start + 2..], '[', ']')
            .expect("tauri::command attribute closing ]")
            + attr_start
            + 3;
        let attr_body = &source[attr_start..attr_end];
        assert!(
            !attr_body.contains("rename_all"),
            "#[tauri::command] must keep default camelCase parameter naming: {attr_body}"
        );
        let mut cursor = attr_end;
        loop {
            let trimmed_start = _skip_ws_and_comments(source, cursor);
            cursor = trimmed_start;
            if source[cursor..].starts_with("#[") {
                let end = _scan_balanced(&source[cursor + 2..], '[', ']')
                    .expect("command attribute closing ]")
                    + cursor
                    + 3;
                assert!(
                    !source[cursor..end].contains("rename_all"),
                    "command attribute must not override rename_all"
                );
                cursor = end;
                continue;
            }
            break;
        }
        let fn_rel = source[cursor..].find("fn ").expect("command signature fn");
        let after_fn = &source[cursor + fn_rel + 3..];
        let paren_open = after_fn.find('(').expect("command signature (");
        let name = after_fn[..paren_open].trim().to_owned();
        let params_start = cursor + fn_rel + 3 + paren_open + 1;
        let params_end = _scan_balanced(&source[params_start..], '(', ')')
            .expect("command parameter list closing )")
            + params_start;
        let params_raw = &source[params_start..params_end];
        let args = _parse_command_arg_names(params_raw);
        parsed.insert(name, args);
        offset = params_end + 1;
    }
    for (name, exp_args) in expected {
        let got = parsed
            .get(name)
            .unwrap_or_else(|| panic!("Missing command definition in ipc/commands.rs: {name}"));
        assert_eq!(
            got, &exp_args,
            "Command parameter names in ipc/commands.rs diverged from CommandContract.ts for {name}"
        );
    }
}

fn _skip_ws_and_comments(source: &str, mut cursor: usize) -> usize {
    loop {
        while let Some(ch) = source[cursor..].chars().next()
            && ch.is_whitespace()
        {
            cursor += ch.len_utf8();
        }
        if source[cursor..].starts_with("//") {
            if let Some(nl) = source[cursor..].find('\n') {
                cursor += nl + 1;
                continue;
            }
            return source.len();
        }
        return cursor;
    }
}

fn _scan_balanced(rest: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, ch) in rest.char_indices() {
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn _parse_command_arg_names(params_raw: &str) -> Vec<String> {
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut angle_depth = 0usize;
    let mut current = String::new();
    let mut args = Vec::new();
    let mut push_param = |slice: &str| {
        let trimmed = slice.trim();
        let cleaned = trimmed
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join(" ");
        if let Some((raw_name, raw_ty)) = cleaned.split_once(':') {
            let ty = raw_ty.trim();
            if ty.starts_with("tauri::WebviewWindow")
                || ty == "WebviewWindow"
                || ty.starts_with("tauri::State<")
                || ty.starts_with("State<")
                || ty.starts_with("tauri::AppHandle")
                || ty == "AppHandle"
            {
                return;
            }
            let name = raw_name
                .trim()
                .strip_prefix("mut ")
                .unwrap_or(raw_name.trim())
                .trim();
            if !name.is_empty() {
                args.push(_snake_to_camel(name));
            }
        }
    };
    for ch in params_raw.chars() {
        match ch {
            '(' => {
                paren_depth += 1;
                current.push(ch);
            }
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                current.push(ch);
            }
            '[' => {
                bracket_depth += 1;
                current.push(ch);
            }
            ']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                current.push(ch);
            }
            '<' => {
                angle_depth += 1;
                current.push(ch);
            }
            '>' => {
                angle_depth = angle_depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if paren_depth == 0 && bracket_depth == 0 && angle_depth == 0 => {
                push_param(&current);
                current.clear();
            }
            _ => current.push(ch)
        }
    }
    push_param(&current);
    args
}

fn _write_command_contract(config: &Config, path: &Path) {
    _verify_commands_rs_param_names();
    let specs = _command_specs(config);
    let spec_names: BTreeSet<&str> = specs.iter().map(|(name, _)| *name).collect();
    let manifest_names: BTreeSet<&str> = crate::ipc::COMMAND_NAMES.iter().copied().collect();
    assert_eq!(
        spec_names, manifest_names,
        "CommandContract.ts specs must match crate::ipc::COMMAND_NAMES"
    );

    let mut content = String::from(
        "// Generated from the Rust desktop IPC command registry. Do not edit.\n\
import type { Action } from \"./Action\";\n\
import type { ApplicationSnapshot } from \"./ApplicationSnapshot\";\n\
import type { ComposerDropEvent } from \"./ComposerDropEvent\";\n\
import type { ConfigurationMenu } from \"./ConfigurationMenu\";\n\
import type { ConfigurationMenuOperation } from \"./ConfigurationMenuOperation\";\n\
import type { ConfigurationMenuRequest } from \"./ConfigurationMenuRequest\";\n\
import type { ContextMenuRequest } from \"./ContextMenuRequest\";\n\
import type { ConversationPromptPart } from \"./ConversationPromptPart\";\n\
import type { HostSettingsChange } from \"./HostSettingsChange\";\n\
import type { InvokeCandidateRequest } from \"./InvokeCandidateRequest\";\n\
import type { LauncherPreferences } from \"./LauncherPreferences\";\n\
import type { LifecycleFailure } from \"./LifecycleFailure\";\n\
import type { LocalizationResourceRequest } from \"./LocalizationResourceRequest\";\n\
import type { OnboardingSnapshot } from \"./OnboardingSnapshot\";\n\
import type { OpenLocalFileRequest } from \"./OpenLocalFileRequest\";\n\
import type { PickComposerFilesRequest } from \"./PickComposerFilesRequest\";\n\
import type { PreparedResources } from \"./PreparedResources\";\n\
import type { PublishQueryRequest } from \"./PublishQueryRequest\";\n\
import type { ReadResultsRequest } from \"./ReadResultsRequest\";\n\
import type { ReadTextRequest } from \"./ReadTextRequest\";\n\
import type { RootSearchSnapshot } from \"./RootSearchSnapshot\";\n\
import type { RuntimeExtensionCommand } from \"./RuntimeExtensionCommand\";\n\
import type { SaveCommandPreferenceRequest } from \"./SaveCommandPreferenceRequest\";\n\
import type { SaveSettingsRequest } from \"./SaveSettingsRequest\";\n\
import type { SettingsActionRequest } from \"./SettingsActionRequest\";\n\
import type { SettingsApplicationUpdate } from \"./SettingsApplicationUpdate\";\n\
import type { SettingsEvent } from \"./SettingsEvent\";\n\
import type { SettingsSearchEntry } from \"./SettingsSearchEntry\";\n\
import type { SettingsSnapshot } from \"./SettingsSnapshot\";\n\
import type { SettingsWindowAction } from \"./SettingsWindowAction\";\n\
import type { SettingsWriteResult } from \"./SettingsWriteResult\";\n\
import type { SourceChunk } from \"./SourceChunk\";\n\
import type { StartupStatus } from \"./StartupStatus\";\n\
import type { ViewEventReceipt } from \"./ViewEventReceipt\";\n\
import type { ViewEventRequest } from \"./ViewEventRequest\";\n\n\
/** Structural channel contract keeping generated bindings free of runtime Tauri imports. */\n\
export interface CommandChannel<T = unknown> {\n    id: number;\n    onmessage: (response: T) => void;\n}\n\n\
export interface CommandContract {\n"
    );
    for (name, spec) in specs {
        content.push_str(&format!("    {name}: {spec};\n"));
    }
    content.push_str(
        "}\n\n\
export type ShellCommand = keyof CommandContract;\n"
    );
    std::fs::write(path, content).expect("write CommandContract.ts");
}

fn _write_isolation_script(path: &Path) {
    let script = _render_isolation_script(crate::ipc::COMMAND_NAMES);
    std::fs::write(path, script).expect("write isolation-index.js");
}
