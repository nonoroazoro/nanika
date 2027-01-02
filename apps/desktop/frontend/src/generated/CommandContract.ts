// Generated from the Rust desktop IPC command registry. Do not edit.
import type { Action } from "./Action";
import type { ApplicationSnapshot } from "./ApplicationSnapshot";
import type { ComposerDropEvent } from "./ComposerDropEvent";
import type { ConfigurationMenu } from "./ConfigurationMenu";
import type { ConfigurationMenuOperation } from "./ConfigurationMenuOperation";
import type { ConfigurationMenuRequest } from "./ConfigurationMenuRequest";
import type { ContextMenuRequest } from "./ContextMenuRequest";
import type { ConversationPromptPart } from "./ConversationPromptPart";
import type { HostSettingsChange } from "./HostSettingsChange";
import type { InvokeCandidateRequest } from "./InvokeCandidateRequest";
import type { LauncherPreferences } from "./LauncherPreferences";
import type { LifecycleFailure } from "./LifecycleFailure";
import type { LocalizationResourceRequest } from "./LocalizationResourceRequest";
import type { OnboardingSnapshot } from "./OnboardingSnapshot";
import type { OpenLocalFileRequest } from "./OpenLocalFileRequest";
import type { PickComposerFilesRequest } from "./PickComposerFilesRequest";
import type { PreparedResources } from "./PreparedResources";
import type { PublishQueryRequest } from "./PublishQueryRequest";
import type { ReadResultsRequest } from "./ReadResultsRequest";
import type { ReadTextRequest } from "./ReadTextRequest";
import type { RootSearchSnapshot } from "./RootSearchSnapshot";
import type { RuntimeExtensionCommand } from "./RuntimeExtensionCommand";
import type { SaveCommandPreferenceRequest } from "./SaveCommandPreferenceRequest";
import type { SaveSettingsRequest } from "./SaveSettingsRequest";
import type { SettingsActionRequest } from "./SettingsActionRequest";
import type { SettingsApplicationUpdate } from "./SettingsApplicationUpdate";
import type { SettingsEvent } from "./SettingsEvent";
import type { SettingsSearchEntry } from "./SettingsSearchEntry";
import type { SettingsSnapshot } from "./SettingsSnapshot";
import type { SettingsWindowAction } from "./SettingsWindowAction";
import type { SettingsWriteResult } from "./SettingsWriteResult";
import type { SourceChunk } from "./SourceChunk";
import type { StartupStatus } from "./StartupStatus";
import type { ViewEventReceipt } from "./ViewEventReceipt";
import type { ViewEventRequest } from "./ViewEventRequest";

/** Structural channel contract keeping generated bindings free of runtime Tauri imports. */
export interface CommandChannel<T = unknown>
{
    id: number;
    onmessage: (response: T) => void;
}

export interface CommandContract
{
    acknowledge_search: { args: { sessionId: number; revision: number; }; result: void; };
    acknowledge_settings_delivery: { args: { deliveryId: number; }; result: void; };
    cancel_onboarding: { args: Record<string, never>; result: void; };
    close_session: { args: { sessionId: number; }; result: void; };
    complete_onboarding: { args: { shortcut: string | null; }; result: void; };
    dismiss_launcher: { args: Record<string, never>; result: void; };
    invoke_candidate: { args: { request: InvokeCandidateRequest; }; result: number; };
    invoke_configuration_menu: {
        args: { request: ConfigurationMenuRequest; operation: ConfigurationMenuOperation; };
        result: void;
    };
    invoke_context_menu: {
        args: {
            request: ContextMenuRequest;
            actionId: string;
            confirmed: boolean;
            disableConfirmation: boolean | null;
        };
        result: ViewEventReceipt | null;
    };
    invoke_settings_action: { args: { request: SettingsActionRequest; }; result: void; };
    open_local_file: { args: { request: OpenLocalFileRequest; }; result: void; };
    open_session: {
        args: { updates: CommandChannel<RootSearchSnapshot>; composerDrops: CommandChannel<ComposerDropEvent>; };
        result: ApplicationSnapshot;
    };
    open_settings: { args: { extensionId: string | null; }; result: void; };
    pick_composer_files: { args: { request: PickComposerFilesRequest; }; result: Array<ConversationPromptPart>; };
    pick_settings_directory: { args: { extensionId: string; key: string; }; result: string | null; };
    present_onboarding: { args: Record<string, never>; result: void; };
    publish_query: { args: { request: PublishQueryRequest; }; result: void; };
    read_configuration_menu: { args: { request: ConfigurationMenuRequest; }; result: ConfigurationMenu; };
    read_context_menu: { args: { request: ContextMenuRequest; }; result: Array<Action>; };
    read_keyboard_layout: { args: Record<string, never>; result: Record<string, string>; };
    read_localization_resources: { args: { request: LocalizationResourceRequest; }; result: PreparedResources; };
    read_onboarding: { args: Record<string, never>; result: OnboardingSnapshot; };
    read_results: { args: { request: ReadResultsRequest; }; result: void; };
    read_settings: { args: { updates: CommandChannel<SettingsEvent> | null; }; result: SettingsSnapshot; };
    read_startup: { args: Record<string, never>; result: StartupStatus; };
    read_startup_diagnostic: { args: { sessionId: number; }; result: LifecycleFailure; };
    read_text: { args: { request: ReadTextRequest; }; result: SourceChunk; };
    save_command_preference: { args: { request: SaveCommandPreferenceRequest; }; result: RuntimeExtensionCommand; };
    save_host_settings: { args: { request: HostSettingsChange; }; result: SettingsWriteResult<LauncherPreferences>; };
    save_settings: { args: { request: SaveSettingsRequest; }; result: SettingsApplicationUpdate; };
    search_settings: { args: { query: string; results: CommandChannel<Array<SettingsSearchEntry>>; }; result: void; };
    set_extension_enabled: { args: { extensionId: string; enabled: boolean; }; result: void; };
    set_shortcut_recording: { args: { recording: boolean; }; result: boolean; };
    set_startup: { args: { enabled: boolean; }; result: StartupStatus; };
    settings_ready: { args: Record<string, never>; result: boolean; };
    settings_window_action: { args: { action: SettingsWindowAction; }; result: void; };
    view_event: { args: { request: ViewEventRequest; }; result: ViewEventReceipt; };
}

export type ShellCommand = keyof CommandContract;
