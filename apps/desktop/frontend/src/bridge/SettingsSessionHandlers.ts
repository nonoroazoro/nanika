import type { ExtensionLifecycle } from "../generated/ExtensionLifecycle";
import type { LocalizationSnapshot } from "../generated/LocalizationSnapshot";
import type { SettingsApplicationUpdate } from "../generated/SettingsApplicationUpdate";
import type { SettingsNavigation } from "../generated/SettingsNavigation";

/**
 * Named callbacks delivered over the retained Settings update Channel.
 */
export interface SettingsSessionHandlers
{
    onUpdate(update: SettingsApplicationUpdate): Promise<void> | void;
    onClose(): void;
    onWindowState(maximized: boolean): void;
    onError(error: unknown): void;
    onLifecycle(revision: number, extensions: ExtensionLifecycle[]): Promise<void> | void;
    onNavigate(navigation: SettingsNavigation): void;
    onLocalization(sessionId: number, snapshot: LocalizationSnapshot): void;
}
