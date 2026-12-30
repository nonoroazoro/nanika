import type { SettingsSessionHandlers } from "./SettingsSessionHandlers";
import type { HostSettingsChange } from "../generated/HostSettingsChange";
import type { LauncherPreferences } from "../generated/LauncherPreferences";
import type { LocalizationResourceRequest } from "../generated/LocalizationResourceRequest";
import type { PreparedResources } from "../generated/PreparedResources";
import type { RuntimeExtensionCommand } from "../generated/RuntimeExtensionCommand";
import type { SaveCommandPreferenceRequest } from "../generated/SaveCommandPreferenceRequest";
import type { SaveSettingsRequest } from "../generated/SaveSettingsRequest";
import type { SettingsActionRequest } from "../generated/SettingsActionRequest";
import type { SettingsApplicationUpdate } from "../generated/SettingsApplicationUpdate";
import type { SettingsSearchEntry } from "../generated/SettingsSearchEntry";
import type { SettingsSnapshot } from "../generated/SettingsSnapshot";
import type { SettingsWindowAction } from "../generated/SettingsWindowAction";
import type { SettingsWriteResult } from "../generated/SettingsWriteResult";
import type { StartupStatus } from "../generated/StartupStatus";

/**
 * Runtime contract between the Settings UI and the host desktop backend.
 */
export interface SettingsHostBridge
{
    readResources(request: Extract<LocalizationResourceRequest, { surface: "settings"; }>): Promise<PreparedResources>;
    read(handlers: SettingsSessionHandlers): Promise<SettingsSnapshot>;
    search(query: string): Promise<SettingsSearchEntry[]>;
    ready(): Promise<boolean>;
    windowAction(action: SettingsWindowAction): Promise<void>;
    saveHost(request: HostSettingsChange): Promise<SettingsWriteResult<LauncherPreferences>>;
    recordShortcut(recording: boolean): Promise<boolean>;
    listenShortcut(handler: () => void): () => void;
    readStartup(): Promise<StartupStatus>;
    setStartup(enabled: boolean): Promise<StartupStatus>;
    setEnabled(extensionId: string, enabled: boolean): Promise<void>;
    invokeAction(request: SettingsActionRequest): Promise<void>;
    save(request: SaveSettingsRequest): Promise<SettingsApplicationUpdate>;
    saveCommandPreference(request: SaveCommandPreferenceRequest): Promise<RuntimeExtensionCommand>;
    pickDirectory(extensionId: string, key: string): Promise<string | null>;
}
