import { tick } from "svelte";

import { resolveActionShortcut } from "./action-shortcuts";
import { configurationMenuOperation, configurationMenuSections } from "./configuration-menu";
import { actionFields } from "../localization/action-fields";
import { localization } from "../localization/state.svelte";
import { TextPresentation } from "../localization/TextPresentation";
import { confirmActionInvocation } from "../ui/action-confirmation";

import type { LauncherMenuHost } from "./LauncherMenuHost";
import type { ConfigurationMenu } from "../generated/ConfigurationMenu";
import type { ExtensionViewSnapshot } from "../generated/ExtensionViewSnapshot";
import type { LocalizedText } from "../generated/LocalizedText";
import type { MenuTarget } from "../generated/MenuTarget";
import type { ContextMenuPresentation } from "../types/ContextMenuPresentation";
import type { ContextMenuSection } from "../types/ContextMenuSection";

/**
 * Coordinates Launcher context menus, extension configuration menus, and the application menu.
 * Computes localized menu sections dynamically for the active locale without hardcoding locales.
 */
export class LauncherMenuController
{
    private readonly _host: LauncherMenuHost;
    private readonly _hasFocus: () => boolean;
    private _contextMenu = $state.raw<ContextMenuPresentation | null>(null);
    private _open = $state(false);
    private _menuRequest = 0;

    /**
     * Create a menu controller coordinated with a {@link LauncherMenuHost}.
     * @param host Owning launcher session host
     * @param hasFocus Focus predicate used to discard stale async menu openings
     */
    constructor(
        host: LauncherMenuHost,
        hasFocus: () => boolean = () => typeof document !== "undefined" && document.hasFocus()
    )
    {
        this._host = host;
        this._hasFocus = hasFocus;
    }

    get contextMenu(): ContextMenuPresentation | null
    {
        return this._contextMenu;
    }

    get open(): boolean
    {
        return this._open;
    }

    get heading(): string | undefined
    {
        return this._open && this._contextMenu?.headingPresentation
            ? this._contextMenu.headingPresentation.name(localization.locale)
            : this._contextMenu?.heading;
    }

    get sections(): ContextMenuSection[] | undefined
    {
        return this._open && this._contextMenu?.resolveSections
            ? this._contextMenu.resolveSections(localization.locale)
            : this._contextMenu?.sections;
    }

    /**
     * Open the context menu for a Root Search result or active extension view item.
     * @param target Host menu target descriptor
     * @param position Pointer coordinates, or `null` for keyboard anchor placement
     */
    async showContextMenu(target: MenuTarget, position: [number, number] | null): Promise<void>
    {
        this.close();
        const application = this._host.application;
        if (!application)
        {
            return;
        }
        const token = ++this._menuRequest;
        const request = { sessionId: application.sessionId, target };
        try
        {
            const actions = await this._host.readContextMenu(request, () => token === this._menuRequest);
            if (!actions)
            {
                return;
            }
            const needsLayout = target.kind === "search"
                && actions.some(action => action.shortcut?.key.kind === "physical");
            let keyboardLayout: Awaited<ReturnType<LauncherMenuHost["readKeyboardLayout"]>> = {};
            if (needsLayout)
            {
                try
                {
                    keyboardLayout = await this._host.readKeyboardLayout();
                }
                catch (error)
                {
                    console.error("Keyboard layout read failed", error);
                }
            }
            if (token !== this._menuRequest || !this._hasFocus() || actions.length === 0)
            {
                return;
            }
            const bundle = target.kind === "view"
                ? this._host.viewPresentation?.resources
                : this._host.rootPresentation(target.extensionId)?.presentation.resources;
            const presentation = new TextPresentation(bundle, application.platform, actionFields(actions));
            const platform = application.platform;
            const shortcuts: Record<string, string[]> = {};
            if (target.kind === "search")
            {
                for (const action of actions)
                {
                    if (action.shortcut)
                    {
                        shortcuts[action.id] = resolveActionShortcut(action.shortcut, platform, keyboardLayout).keys;
                    }
                }
            }
            this._contextMenu = { request, actions, position, presentation, shortcuts };
            this._open = true;
        }
        catch (error)
        {
            console.error("Context menu preparation failed", error);
            if (token === this._menuRequest)
            {
                this._host.reportOperationFailure(error);
            }
        }
    }

    /**
     * Toggle or open the app/extension menu anchored to a trigger element.
     * @param trigger Trigger element anchoring the popup
     * @param extension Active extension route snapshot when opened from an extension view
     */
    async showAppMenu(trigger: HTMLElement | undefined, extension?: ExtensionViewSnapshot): Promise<void>
    {
        const wasOpen = this._open && this._contextMenu?.request === null
            && this._contextMenu.settingsExtensionId === extension?.extensionId;
        this.close();
        if (wasOpen)
        {
            return;
        }
        const token = this._menuRequest;
        const application = this._host.application;
        const request = extension && application
            ? { sessionId: application.sessionId, routeId: extension.routeId, instanceId: extension.instanceId }
            : null;
        try
        {
            let snapshot: ConfigurationMenu | null = null;
            if (request)
            {
                snapshot = await this._host.readConfigurationMenu(request, () => token === this._menuRequest);
                if (!snapshot)
                {
                    return;
                }
            }
            await tick();
            const currentRoute = this._host.navigation.current;
            if (token !== this._menuRequest || !this._hasFocus())
            {
                return;
            }
            if (
                request
                && (currentRoute?.routeId !== request.routeId || currentRoute.instanceId !== request.instanceId)
            )
            {
                return;
            }
            const settings = {
                id: "settings",
                title: localization.text({ message: "settings-title" }),
                enabled: true,
                allow_default_execution: false,
                style: "secondary" as const,
                group: null
            };
            const prepared = this._host.viewPresentation;
            let actionPresentation: TextPresentation | undefined;
            if (request && snapshot && prepared && application)
            {
                const menuActions = snapshot.groups.flatMap(group =>
                {
                    return group.items.flatMap(item =>
                    {
                        return item.kind === "action" ? [item.action] : [];
                    });
                });
                actionPresentation = new TextPresentation(
                    prepared.resources,
                    application.platform,
                    actionFields(menuActions)
                );
            }
            const resolveSections: ContextMenuPresentation["resolveSections"] = locale =>
            {
                const settingsItem = {
                    items: [{ ...settings, title: localization.text({ message: "settings-title" }, undefined, locale) }]
                };
                if (request && snapshot && prepared)
                {
                    return [
                        ...configurationMenuSections(
                            snapshot,
                            this._host.configurationPending,
                            value => prepared.text(value, locale)
                        ),
                        settingsItem
                    ];
                }
                return [settingsItem];
            };
            const sections = request && snapshot ? resolveSections(localization.locale) : undefined;
            const heading = extension ? prepared?.name(localization.locale) : "Nanika";
            this._contextMenu = {
                presentation: actionPresentation,
                resolveSections,
                request: null,
                settingsExtensionId: extension?.extensionId,
                extensionIconUrl: extension?.extensionIconUrl,
                heading,
                headingPresentation: extension ? prepared ?? undefined : undefined,
                shortcuts: { settings: [application?.platform === "macos" ? "⌘" : "Ctrl", ","] },
                actions: [settings],
                ...(request && snapshot ? { configurationMenu: { request, snapshot }, sections } : {}),
                position: null,
                anchor: trigger
            };
            this._open = true;
        }
        catch (error)
        {
            console.error("Menu presentation failed", error);
            if (token === this._menuRequest)
            {
                this._host.reportOperationFailure(error);
            }
        }
    }

    /**
     * Close the active menu and freeze its displayed locale text for the exit transition.
     */
    close(): void
    {
        this._menuRequest++;
        if (this._open && this._contextMenu)
        {
            this._contextMenu = {
                ...this._contextMenu,
                heading: this._contextMenu.headingPresentation?.name(localization.locale)
                    ?? this._contextMenu.heading,
                sections: this.sections,
                locale: localization.locale
            };
        }
        this._open = false;
    }

    /**
     * Release retained menu presentation state once closed.
     */
    clearIfClosed(): void
    {
        if (!this._open)
        {
            this._contextMenu = null;
        }
    }

    /**
     * Deactivate and discard menu presentation when the launcher hides or loses focus.
     */
    deactivate(): void
    {
        this.close();
        this._contextMenu = null;
    }

    /**
     * Invoke an item from the currently presented menu snapshot, prompting for confirmation if declared.
     * @param actionId Invoked menu item identifier
     */
    async invoke(actionId: string): Promise<void>
    {
        this.close();
        const current = this._contextMenu;
        if (!current)
        {
            return;
        }
        const action = (current.sections?.flatMap(section => section.items) ?? current.actions)
            .find(item => item.id === actionId);
        let confirmed = false;
        let disableConfirmation = false;
        try
        {
            if (action?.confirmation_title)
            {
                if (!current.presentation)
                {
                    return;
                }
                const fallbackIcon = current.extensionIconUrl
                    ? { kind: "image" as const, url: current.extensionIconUrl }
                    : null;
                const decision = await confirmActionInvocation({
                    action,
                    confirmationTitle: action.confirmation_title,
                    presentation: current.presentation,
                    locale: () => localization.locale,
                    icon: action.icon ? { kind: "symbol", name: action.icon } : fallbackIcon,
                    authorize: () => !this._host.disposed
                });
                if (!decision)
                {
                    return;
                }
                confirmed = decision.invocation === "confirmed";
                disableConfirmation = decision.disableConfirmation;
            }
            if (current.request)
            {
                const request = current.request;
                if (request.target.kind === "view")
                {
                    await this._host.sendViewMenuEvent(request, actionId, confirmed);
                }
                else
                {
                    await this._host.invokeCandidateFromMenu(request, actionId, confirmed, disableConfirmation);
                }
            }
            else if (current.configurationMenu && actionId !== "settings")
            {
                const operation = configurationMenuOperation(current.configurationMenu.snapshot, actionId, confirmed);
                if (!operation)
                {
                    return;
                }
                try
                {
                    await this._host.invokeConfigurationMenuAction(current.configurationMenu.request, operation);
                }
                finally
                {
                    // A menu reopened during this write must fetch the committed state next time.
                    const activeMenu = this._contextMenu?.configurationMenu?.request;
                    if (
                        activeMenu?.routeId === current.configurationMenu.request.routeId
                        && activeMenu.instanceId === current.configurationMenu.request.instanceId
                    )
                    {
                        this.close();
                    }
                }
            }
            else if (actionId === "settings")
            {
                await this._host.openSettings(current.settingsExtensionId);
            }
        }
        catch (error)
        {
            console.error("Menu invocation failed", error);
            this._host.reportOperationFailure(error);
        }
    }

    /**
     * Resolve localized menu labels using the presentation active while the menu opened or exited.
     * @param value Menu text descriptor
     */
    text(value: LocalizedText): string
    {
        if (typeof value === "string")
        {
            return value;
        }
        if (!this._contextMenu?.presentation)
        {
            throw new Error("The menu presentation is unavailable.");
        }
        return this._contextMenu.presentation.text(
            value,
            this._open ? localization.locale : (this._contextMenu.locale ?? localization.locale)
        );
    }
}
