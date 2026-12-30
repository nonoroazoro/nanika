import type { NanikaBridge } from "../bridge/NanikaBridge";
import type { Action } from "../generated/Action";
import type { ApplicationSnapshot } from "../generated/ApplicationSnapshot";
import type { ConfigurationMenu } from "../generated/ConfigurationMenu";
import type { ContextMenuRequest } from "../generated/ContextMenuRequest";
import type { ExtensionPresentation } from "../localization/ExtensionPresentation";
import type { NavigationSnapshot } from "../types/NavigationSnapshot";
import type { RootPresentation } from "../types/RootPresentation";

/**
 * Host contract exposed to {@link LauncherMenuController} by the active launcher session.
 */
export interface LauncherMenuHost
{
    readonly application: ApplicationSnapshot | null;
    readonly configurationPending: boolean;
    readonly disposed: boolean;
    readonly navigation: NavigationSnapshot;
    readonly viewPresentation: ExtensionPresentation | null;
    invokeCandidateFromMenu(
        request: ContextMenuRequest,
        actionId: string,
        confirmed: boolean,
        disableConfirmation?: boolean
    ): Promise<void>;
    invokeConfigurationMenuAction(
        request: Parameters<NanikaBridge["invokeConfigurationMenu"]>[0],
        operation: Parameters<NanikaBridge["invokeConfigurationMenu"]>[1]
    ): Promise<boolean>;
    openSettings(extensionId?: string): Promise<void>;
    readConfigurationMenu(
        request: Parameters<NanikaBridge["readConfigurationMenu"]>[0],
        isCurrent?: () => boolean
    ): Promise<ConfigurationMenu | null>;
    readContextMenu(request: ContextMenuRequest, isCurrent?: () => boolean): Promise<Action[] | null>;
    readKeyboardLayout(): ReturnType<NanikaBridge["readKeyboardLayout"]>;
    reportOperationFailure(error: unknown): void;
    rootPresentation(extensionId: string): RootPresentation | undefined;
    sendViewMenuEvent(request: ContextMenuRequest, actionId: string, confirmed: boolean): Promise<number | null>;
}
