import { tick } from "svelte";
import { SvelteMap, SvelteSet } from "svelte/reactivity";

import { settingsAnchor } from "./anchor";
import { settingsFailure } from "./error-presentation";
import { ExtensionSettingsState } from "./ExtensionSettingsState.svelte";
import { propertyGroups } from "./properties";
import { SettingsApplications } from "./SettingsApplications";
import { SettingsSearchState } from "./SettingsSearchState.svelte";
import { SettingsState } from "./SettingsState.svelte";
import { StartupSettings } from "./StartupSettings.svelte";
import { ExtensionPresentation } from "../localization/ExtensionPresentation";
import { operationFailure } from "../localization/operation-errors";
import { PresentationLoader } from "../localization/PresentationLoader.svelte";
import { ProgressPresentation } from "../localization/ProgressPresentation";
import { localization } from "../localization/state.svelte";
import { uiActivity } from "../ui/activity";

import type { LauncherSettings } from "./LauncherSettings";
import type { SettingsError } from "./SettingsError";
import type { SettingsHostBridge } from "../bridge/SettingsHostBridge";
import type { ExtensionLifecycle } from "../generated/ExtensionLifecycle";
import type { ExtensionResourceScope } from "../generated/ExtensionResourceScope";
import type { ExtensionSettings } from "../generated/ExtensionSettings";
import type { LocalizationResourceRequest } from "../generated/LocalizationResourceRequest";
import type { LocalizationSnapshot } from "../generated/LocalizationSnapshot";
import type { LocalizedText } from "../generated/LocalizedText";
import type { OperationError } from "../generated/OperationError";
import type { SettingsActionRequest } from "../generated/SettingsActionRequest";
import type { SettingsApplicationUpdate } from "../generated/SettingsApplicationUpdate";
import type { SettingsNavigation } from "../generated/SettingsNavigation";
import type { SettingsSearchTarget } from "../generated/SettingsSearchTarget";
import type { SettingsSnapshot } from "../generated/SettingsSnapshot";
import type { SettingsWindowAction } from "../generated/SettingsWindowAction";
import type { TargetPlatform } from "../generated/TargetPlatform";

export interface InlinePropertyActionState
{
    phase: "error" | "idle" | "running" | "success";
    error: OperationError | null;
    generation: number;
    instanceId: number | null;
}

type SettingsResourceRequest = Extract<LocalizationResourceRequest, { surface: "settings"; }>;

interface SettingsRevealHandler
{
    onClearHighlight?: () => void;
    onReveal?: (page: string, target: SettingsSearchTarget, anchor: string) => boolean;
}

/**
 * Coordinates Settings session loading, extension lifecycle merging, localization bundles,
 * configuration writes, and search/navigation state behind {@link SettingsHostBridge}.
 */
export class SettingsController
{
    readonly presentationLoader: PresentationLoader<SettingsResourceRequest>;
    readonly startup: StartupSettings;
    readonly search: SettingsSearchState;
    readonly toggling = new SvelteMap<string, number>();
    readonly busyCommands = new SvelteSet<string>();
    readonly commandErrors = new SvelteMap<string, OperationError>();

    /**
     * Active extension settings descriptor matching the sidebar selection.
     */
    readonly selected: ExtensionSettings | null = $derived(
        this.extensions.find(extension => extension.id === this._selection) ?? null
    );

    /**
     * Schema property groups belonging to the selected extension configuration.
     */
    readonly groups = $derived(
        propertyGroups(
            this.selected?.configuration?.contribution.properties ?? {},
            this.selected?.configuration?.contribution.title ?? ""
        )
    );

    private readonly _bridge: SettingsHostBridge;
    private readonly _applications = new SettingsApplications();
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    private readonly _extensionOps = new Map<string, Promise<void>>();
    private readonly _inlineActions = new SvelteMap<string, InlinePropertyActionState>();
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    private readonly _inlineActionTimers = new Map<string, ReturnType<typeof setTimeout>>();
    private _retryAbort: AbortController | null = null;
    private _onClearHighlight: (() => void) | undefined;
    private _onReveal: ((page: string, target: SettingsSearchTarget, anchor: string) => boolean) | undefined;

    private _notification = $state<SettingsError | null>(null);
    private _customControls = $state(false);
    private _maximized = $state(false);
    private _windowError = $state<OperationError | null>(null);
    private _snapshot = $state.raw<SettingsSnapshot | null>(null);
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    private _presentations = $state.raw<ReadonlyMap<string, ExtensionPresentation>>(new Map());
    private _presentationSession: number | null = null;
    private _host = $state.raw<SettingsState<LauncherSettings> | null>(null);
    private _states = $state.raw<Record<string, ExtensionSettingsState>>({});
    private _selection = $state("general");
    private _loading = $state(true);
    private _loadError = $state<OperationError | null>(null);
    private _revealed = $state<string | null>(null);
    private _navigationRevision = 0;
    private _requestedNavigation: SettingsNavigation | null = null;
    private _lifecycleRevision = 0;
    private _lifecycle: ExtensionLifecycle[] = [];
    private _disposed = false;

    /**
     * Create a Settings controller bound to a host bridge implementation.
     * @param bridge Runtime Settings bridge seam
     */
    constructor(bridge: SettingsHostBridge)
    {
        this._bridge = bridge;
        this.presentationLoader = new PresentationLoader(async request => this._bridge.readResources(request));
        this.startup = new StartupSettings(
            async () => this._bridge.readStartup(),
            async enabled => this._bridge.setStartup(enabled)
        );
        this.search = new SettingsSearchState(async query => this._bridge.search(query));
    }

    get notification(): SettingsError | null
    {
        return this._notification;
    }

    get customControls(): boolean
    {
        return this._customControls;
    }

    get maximized(): boolean
    {
        return this._maximized;
    }

    get windowError(): OperationError | null
    {
        return this._windowError;
    }

    get snapshot(): SettingsSnapshot | null
    {
        return this._snapshot;
    }

    get presentations(): ReadonlyMap<string, ExtensionPresentation>
    {
        return this._presentations;
    }

    get host(): SettingsState<LauncherSettings> | null
    {
        return this._host;
    }

    get selection(): string
    {
        return this._selection;
    }

    get loading(): boolean
    {
        return this._loading;
    }

    get loadError(): OperationError | null
    {
        return this._loadError;
    }

    get revealed(): string | null
    {
        return this._revealed;
    }

    get extensions(): ExtensionSettings[]
    {
        return this._snapshot?.extensions ?? [];
    }

    get selectedState(): ExtensionSettingsState | undefined
    {
        return this._states[this._selection];
    }

    // The supported native adapters use custom caption controls only on Windows.
    get searchShortcut(): "Control+F" | "Meta+F"
    {
        return this._customControls ? "Control+F" : "Meta+F";
    }

    /**
     * Start Settings session loading and subscribe to window activity updates.
     * @param options Optional DOM reveal hook invoked after navigation settles
     */
    mount(options: SettingsRevealHandler = {}): () => void
    {
        this._disposed = false;
        this._retryAbort?.abort();
        this._retryAbort = new AbortController();
        this._onReveal = options.onReveal;
        this._onClearHighlight = options.onClearHighlight;
        this._prepare();
        void this.loadStartup();
        let active = false;
        const stopActivity = uiActivity.subscribe(activity =>
        {
            this.search.setVisible(activity.visible);
            const next = activity.visible && activity.focused;
            if (next && !active)
            {
                void this.loadStartup();
            }
            active = next;
        });
        return () =>
        {
            this._disposed = true;
            this._retryAbort?.abort();
            this._retryAbort = null;
            this._disposeInlineActions();
            stopActivity();
            this.presentationLoader.cancel();
        };
    }

    /**
     * Load the initial Settings snapshot and prepare extension localization bundles.
     */
    async load(): Promise<void>
    {
        this._loading = true;
        this._loadError = null;
        try
        {
            const loaded = await this._bridge.read({
                onUpdate: async update => this._application(update),
                onClose: () =>
                {
                    this._closed();
                },
                onWindowState: next =>
                {
                    this._maximized = next;
                },
                onError: error =>
                {
                    console.error("Settings progress receipt failed", error);
                },
                onLifecycle: async (revision, updates) => this._handleLifecycle(revision, updates),
                onNavigate: next =>
                {
                    this._handleRequestedNavigation(next);
                },
                onLocalization: (sessionId, next) =>
                {
                    this._handleLocalization(sessionId, next);
                }
            });
            // Host messages must use the saved locale even when package preparation fails.
            if (this._disposed)
            {
                return;
            }
            localization.initialize(loaded.sessionId, loaded.localization, loaded.platform);
            // Prepare immutable package names before exposing metadata to the sidebar or search.
            const prepared = await this._preparePresentations(loaded.extensions, loaded.sessionId, loaded.platform);
            if (this._disposed)
            {
                return;
            }
            loaded.general.language = localization.preference;
            this._presentations = prepared;
            this._presentationSession = loaded.sessionId;
            if (this._lifecycleRevision <= loaded.lifecycleRevision)
            {
                this._lifecycleRevision = loaded.lifecycleRevision;
                this._lifecycle = loaded.extensions;
            }
            this._snapshot = loaded;
            this._handleRequestedNavigation(this._snapshot.navigation);
            this._maximized = this._snapshot.maximized;
            this._host = new SettingsState<LauncherSettings>(
                { values: loaded.general, saved: loaded.general, effective: loaded.general, error: null },
                async request => this._bridge.saveHost(request)
            );
            if (loaded.shortcutError)
            {
                this._host.requireConfirmation("launcherShortcut", loaded.shortcutError);
            }
            // Snapshot replies and Channel updates share the same ordering rules.
            // A delayed progress message must not replace a terminal result during loading.
            for (const extension of this._snapshot.extensions)
            {
                if (extension.application)
                {
                    this._applications.record(extension.application);
                }
            }
            this._states = {};
            for (const extension of this._snapshot.extensions)
            {
                this._observeConfiguration(extension);
            }
            await this._refreshProgress();
            if (this._lifecycleRevision > this._snapshot.lifecycleRevision)
            {
                await this.mergeLifecycle();
            }
        }
        catch (error)
        {
            if (!this._disposed)
            {
                console.error("Settings could not load", error);
                this._loadError = operationFailure(error, "settingsReadFailed");
            }
        }
        finally
        {
            this._loading = false;
            if (!this._loadError && !this._disposed)
            {
                if (this._requestedNavigation)
                {
                    void this.selectPage(this._requestedNavigation.extensionId ?? "general", { kind: "page" });
                }
                this.search.refresh();
            }
        }
    }

    /**
     * Notify the desktop shell that the Settings WebView is ready and record chrome mode.
     */
    async ready(): Promise<void>
    {
        this._windowError = null;
        try
        {
            await tick();
            this._customControls = await this._bridge.ready();
        }
        catch (error)
        {
            console.error("Settings window could not finish updating", error);
            this._windowError = operationFailure(error, "settingsReadyFailed");
        }
    }

    /**
     * Refresh launch-at-login startup status.
     */
    async loadStartup(): Promise<void>
    {
        try
        {
            await this.startup.refresh();
        }
        catch (error)
        {
            console.error("Startup settings could not load", error);
        }
    }

    /**
     * Reconcile the latest extension lifecycle snapshot and refresh presentations.
     */
    async mergeLifecycle(): Promise<void>
    {
        if (!this._snapshot)
        {
            return;
        }
        const current = this._snapshot;
        const revision = this._lifecycleRevision;
        const updatesToApply = this._lifecycle;
        const accepted = await this.presentationLoader.run(async (_resources, isCurrent) =>
        {
            const prepared = await this._preparePresentations(updatesToApply, current.sessionId, current.platform);
            if (
                !isCurrent() || this._snapshot?.sessionId !== current.sessionId
                || revision !== this._lifecycleRevision
            )
            {
                return undefined;
            }
            return prepared;
        }, prepared =>
        {
            const latest = this._snapshot;
            if (!latest)
            {
                return;
            }
            // eslint-disable-next-line svelte/prefer-svelte-reactivity
            const updates = new Map(updatesToApply.map(extension => [extension.id, extension]));
            for (const extension of updatesToApply)
            {
                this._observeConfiguration(extension);
            }
            this._presentations = prepared;
            this._snapshot = {
                ...latest,
                lifecycleRevision: revision,
                extensions: latest.extensions.map(extension => ({
                    ...extension,
                    ...updates.get(extension.id)
                }))
            };
            this._reconcileInlineActions();
        });
        if (!accepted)
        {
            return;
        }
        await this._refreshProgress();
        this.search.refresh();
    }

    /**
     * Enable or disable an extension through the host registry.
     * @param id Target extension identifier
     * @param enabled Desired enabled state
     */
    async setEnabled(id: string, enabled: boolean): Promise<void>
    {
        this._notification = null;
        this.toggling.set(id, Date.now());
        try
        {
            await this._bridge.setEnabled(id, enabled);
        }
        catch (error)
        {
            this.notify(settingsFailure(error));
        }
        finally
        {
            this.toggling.delete(id);
        }
    }

    /**
     * Update sidebar query text and reset previous anchor reveal state.
     * @param query Search filter string
     */
    updateQuery(query: string): void
    {
        this._revealed = null;
        this.search.update(query);
    }

    /**
     * Navigate to a Settings page or specific target anchor.
     * @param page Page identifier (`"general"`, `"about"`, or extension id)
     * @param target Target section, field, action, or page descriptor
     */
    async selectPage(page: string, target: SettingsSearchTarget): Promise<void>
    {
        this.selectedState?.commitEdits();
        if (this._selection !== page)
        {
            this._revealed = null;
            this._notification = null;
        }
        this._selection = page;
        const revision = ++this._navigationRevision;
        if (page === "general")
        {
            void this.loadStartup();
        }
        await tick();
        if (revision !== this._navigationRevision)
        {
            return;
        }
        const anchor = settingsAnchor(page, target);
        if (this._onReveal && !this._onReveal(page, target, anchor))
        {
            this.search.refresh();
            this.notify({ code: "unknownSetting", path: [] });
            return;
        }
        this._revealed = anchor;
    }

    /**
     * Surface a Settings notification banner.
     * @param error Structured Settings or host error
     */
    notify(error: SettingsError): void
    {
        this._notification = error;
    }

    /**
     * Dismiss the active notification banner.
     */
    clearNotification(): void
    {
        this._notification = null;
    }

    /**
     * Perform a Settings window chrome action (drag, minimize, maximize toggle, or close).
     * @param action Host window action payload
     */
    windowAction(action: SettingsWindowAction): void
    {
        this._windowError = null;
        void this._bridge.windowAction(action).catch(error =>
        {
            const code = {
                drag: "windowDragFailed",
                minimize: "windowMinimizeFailed",
                toggleMaximize: "windowResizeFailed",
                close: "windowCloseFailed"
            } as const;
            this._windowError = operationFailure(error, code[action.kind]);
        });
    }

    /**
     * Format localized text belonging either to the host bundle or a prepared extension scope.
     * @param value Text value or localized message reference
     * @param scope Owning extension resource scope when translating extension metadata
     */
    text(value: LocalizedText, scope?: ExtensionResourceScope): string
    {
        if (!scope)
        {
            return localization.text(value);
        }
        const prepared = this._presentations.get(scope.extensionId);
        if (!prepared || prepared.resources?.identity !== scope.identity)
        {
            throw new Error("Settings text does not belong to its prepared package.");
        }
        return prepared.text(value, localization.locale);
    }

    /**
     * Delegate a directory-setting picker request to the host bridge.
     * @param extensionId Owning extension identifier
     * @param key Configuration property key
     */
    async pickDirectory(extensionId: string, key: string): Promise<string | null>
    {
        return this._bridge.pickDirectory(extensionId, key);
    }

    /**
     * Invoke an extension-declared Settings action.
     * @param request Action invocation descriptor
     */
    async invokeAction(request: SettingsActionRequest): Promise<void>
    {
        await this._serializeExtensionOp(request.extensionId, async () =>
            _retryPendingOperation(
                async () => this._bridge.invokeAction(request),
                this._retryAbort?.signal
            ));
    }

    /**
     * Persist a command visibility or confirmation override and update the local snapshot cleanly.
     * @param extensionId Owning extension identifier
     * @param command Declared command identifier
     * @param patch Updated visibility or confirmation flag
     */
    async saveCommandPreference(
        extensionId: string,
        command: string,
        patch: { enabled?: boolean; requireConfirmation?: boolean; }
    ): Promise<void>
    {
        const mapKey = this._inlineActionKey(extensionId, command);
        if (this.busyCommands.has(mapKey))
        {
            return;
        }
        this.busyCommands.add(mapKey);
        this.commandErrors.delete(mapKey);
        try
        {
            const updated = await this._serializeExtensionOp(extensionId, async () =>
                _retryPendingOperation(
                    async () => this._bridge.saveCommandPreference({ extensionId, command, ...patch }),
                    this._retryAbort?.signal
                ));
            const snapshot = this._snapshot;
            if (!this._disposed && snapshot)
            {
                this._snapshot = {
                    ...snapshot,
                    extensions: snapshot.extensions.map(extension =>
                    {
                        if (extension.id !== extensionId)
                        {
                            return extension;
                        }
                        return {
                            ...extension,
                            commands: extension.commands.map(item =>
                            {
                                return item.command === command ? updated : item;
                            })
                        };
                    })
                };
            }
        }
        catch (error)
        {
            if (!this._disposed)
            {
                this.commandErrors.set(mapKey, operationFailure(error, "preferencesSaveFailed"));
            }
        }
        finally
        {
            this.busyCommands.delete(mapKey);
        }
    }

    /**
     * Snapshot of busy command identifiers for the active extension page.
     * @param extensionId Owning extension identifier
     */
    busyCommandsFor(extensionId: string): ReadonlySet<string>
    {
        const prefix = `${extensionId}\0`;
        // eslint-disable-next-line svelte/prefer-svelte-reactivity
        const keys = new Set<string>();
        for (const entry of this.busyCommands)
        {
            if (entry.startsWith(prefix))
            {
                keys.add(entry.slice(prefix.length));
            }
        }
        return keys;
    }

    /**
     * Snapshot of save errors keyed by command identifier for the active extension page.
     * @param extensionId Owning extension identifier
     */
    commandErrorsFor(extensionId: string): ReadonlyMap<string, OperationError>
    {
        const prefix = `${extensionId}\0`;
        // eslint-disable-next-line svelte/prefer-svelte-reactivity
        const map = new Map<string, OperationError>();
        for (const [entry, error] of this.commandErrors)
        {
            if (entry.startsWith(prefix))
            {
                map.set(entry.slice(prefix.length), error);
            }
        }
        return map;
    }

    /**
     * Read controller-owned inline property action state for an extension field.
     * @param extensionId Extension identifier
     * @param propertyKey Property schema key
     */
    inlinePropertyAction(extensionId: string, propertyKey: string): InlinePropertyActionState | undefined
    {
        return this._inlineActions.get(this._inlineActionKey(extensionId, propertyKey));
    }

    /**
     * Clear transient inline property action status (e.g. after editing the property value).
     * @param extensionId Extension identifier
     * @param propertyKey Property schema key
     */
    clearInlinePropertyAction(extensionId: string, propertyKey: string): void
    {
        const mapKey = this._inlineActionKey(extensionId, propertyKey);
        this._clearInlineActionTimer(mapKey);
        const current = this._inlineActions.get(mapKey);
        if (!current)
        {
            return;
        }
        if (current.phase === "running")
        {
            this._inlineActions.set(mapKey, {
                phase: "idle",
                error: null,
                generation: current.generation + 1,
                instanceId: current.instanceId
            });
        }
        else
        {
            this._inlineActions.delete(mapKey);
        }
    }

    /**
     * Flush pending property edits, validate current extension authority, and run an inline property action.
     * @param extensionId Extension identifier
     * @param propertyKey Property schema key
     * @param actionId Settings action identifier
     */
    async invokeInlinePropertyAction(extensionId: string, propertyKey: string, actionId: string): Promise<void>
    {
        const mapKey = this._inlineActionKey(extensionId, propertyKey);
        const existing = this._inlineActions.get(mapKey);
        if (existing?.phase === "running")
        {
            return;
        }
        const extension = this.extensions.find(item => item.id === extensionId);
        const state = this._states[extensionId];
        if (!extension || !state || !extension.enabled || extension.pending || extension.instanceId === null)
        {
            return;
        }
        const targetInstanceId = extension.instanceId;
        const generation = (existing?.generation ?? 0) + 1;
        this._clearInlineActionTimer(mapKey);
        this._inlineActions.set(mapKey, {
            phase: "running",
            error: null,
            generation,
            instanceId: targetInstanceId
        });

        const isCurrent = (): boolean =>
        {
            if (this._disposed || this._inlineActions.get(mapKey)?.generation !== generation)
            {
                return false;
            }
            const latest = this.extensions.find(item => item.id === extensionId);
            return Boolean(
                latest && latest.enabled && !latest.pending && latest.instanceId === targetInstanceId
            );
        };

        try
        {
            const settled = await state.flushAll(propertyKey);
            if (!settled || !isCurrent())
            {
                if (this._inlineActions.get(mapKey)?.generation === generation)
                {
                    this._inlineActions.delete(mapKey);
                }
                return;
            }
            await this.invokeAction({
                extensionId,
                instanceId: targetInstanceId,
                actionId,
                confirmed: false
            });
            if (!isCurrent())
            {
                if (this._inlineActions.get(mapKey)?.generation === generation)
                {
                    this._inlineActions.delete(mapKey);
                }
                return;
            }
            this._inlineActions.set(mapKey, {
                phase: "success",
                error: null,
                generation,
                instanceId: targetInstanceId
            });
            this._inlineActionTimers.set(
                mapKey,
                setTimeout(() =>
                {
                    this._inlineActionTimers.delete(mapKey);
                    const latest = this._inlineActions.get(mapKey);
                    if (!this._disposed && latest?.generation === generation && latest.phase === "success")
                    {
                        this._inlineActions.delete(mapKey);
                    }
                }, 2000)
            );
        }
        catch (error)
        {
            if (!isCurrent())
            {
                if (this._inlineActions.get(mapKey)?.generation === generation)
                {
                    this._inlineActions.delete(mapKey);
                }
                return;
            }
            this._inlineActions.set(mapKey, {
                phase: "error",
                error: operationFailure(error, "invocationUnconfirmed"),
                generation,
                instanceId: targetInstanceId
            });
        }
    }

    private _inlineActionKey(extensionId: string, propertyKey: string): string
    {
        return `${extensionId}\0${propertyKey}`;
    }

    private _clearInlineActionTimer(mapKey: string): void
    {
        const timer = this._inlineActionTimers.get(mapKey);
        if (timer !== undefined)
        {
            clearTimeout(timer);
            this._inlineActionTimers.delete(mapKey);
        }
    }

    private _reconcileInlineActions(): void
    {
        for (const [mapKey, entry] of Array.from(this._inlineActions.entries()))
        {
            const separator = mapKey.indexOf("\0");
            const extensionId = separator >= 0 ? mapKey.slice(0, separator) : mapKey;
            const latest = this.extensions.find(item => item.id === extensionId);
            if (
                !latest || !latest.enabled || latest.instanceId === null
                || latest.instanceId !== entry.instanceId
            )
            {
                this._clearInlineActionTimer(mapKey);
                this._inlineActions.delete(mapKey);
            }
        }
    }

    private _disposeInlineActions(): void
    {
        for (const timer of this._inlineActionTimers.values())
        {
            clearTimeout(timer);
        }
        this._inlineActionTimers.clear();
        for (const [mapKey, entry] of Array.from(this._inlineActions.entries()))
        {
            if (entry.phase === "running")
            {
                this._inlineActions.set(mapKey, {
                    ...entry,
                    phase: "idle",
                    generation: entry.generation + 1
                });
            }
        }
    }

    private async _serializeExtensionOp<T>(extensionId: string, operation: () => Promise<T>): Promise<T>
    {
        const previous = this._extensionOps.get(extensionId) ?? Promise.resolve();
        const run = previous.then(operation);
        const queued = run.then(
            () => undefined,
            () => undefined
        );
        this._extensionOps.set(extensionId, queued);
        try
        {
            return await run;
        }
        finally
        {
            if (this._extensionOps.get(extensionId) === queued)
            {
                this._extensionOps.delete(extensionId);
            }
        }
    }

    private _prepare(): void
    {
        this._windowError = null;
        this._selection = "general";
        void this.load().then(async () => this.ready()).catch(error =>
        {
            console.error("Settings could not finish opening", error);
            this._loadError = operationFailure(error, "settingsReadFailed");
        });
    }

    private _handleLocalization(sessionId: number, next: LocalizationSnapshot): void
    {
        if (!localization.accept(sessionId, next) || !this._host)
        {
            return;
        }
        // Reconcile after accepted writes; SettingsState preserves unrelated drafts and caret state.
        const current = this._host;
        current.observe(() => ({
            values: { ...current.saved, language: localization.preference },
            saved: { ...current.saved, language: localization.preference },
            effective: current.effective ? { ...current.effective, language: localization.preference } : null,
            error: null
        }));
    }

    private _handleRequestedNavigation(next: SettingsNavigation): void
    {
        if (this._requestedNavigation && next.revision <= this._requestedNavigation.revision)
        {
            return;
        }
        this._requestedNavigation = next;
        this.search.update("");
        if (!this._loading)
        {
            void this.selectPage(next.extensionId ?? "general", { kind: "page" });
        }
    }

    private async _application(update: SettingsApplicationUpdate): Promise<void>
    {
        if (this._applications.record(update))
        {
            await this._prepareProgress(update);
        }
    }

    private async _prepareProgress(update: SettingsApplicationUpdate): Promise<void>
    {
        const state = this._states[update.extensionId];
        const current = this._snapshot;
        if (!state || !current || update.result.status !== "running" || !update.result.progress)
        {
            return;
        }
        try
        {
            const scope = update.resourceScope;
            if (scope && scope.extensionId !== update.extensionId)
            {
                throw new Error("Progress resources do not belong to the operation owner.");
            }
            const retained = this._presentations.get(update.extensionId)?.resources;
            let bundle = scope ? retained : undefined;
            if (scope && bundle?.identity !== scope.identity)
            {
                bundle = await this.presentationLoader.resources.load({
                    surface: "settings",
                    sessionId: current.sessionId,
                    scope
                });
            }
            // Terminal results bypass progress preparation and must never be replaced by its late completion.
            if (
                this._snapshot?.sessionId !== current.sessionId
                || this._applications.current(update.extensionId) !== update
            )
            {
                return;
            }
            state.progress.set(
                update.key,
                new ProgressPresentation(
                    update.result.progress,
                    bundle,
                    current.platform,
                    state.progress.get(update.key)
                )
            );
        }
        catch (error)
        {
            if (this._applications.current(update.extensionId) === update)
            {
                this.presentationLoader.reportError(error);
            }
        }
    }

    private async _refreshProgress(): Promise<void>
    {
        for (const extension of this._snapshot?.extensions ?? [])
        {
            const update = this._applications.current(extension.id);
            if (update)
            {
                await this._prepareProgress(update);
            }
        }
    }

    private async _handleLifecycle(revision: number, updates: ExtensionLifecycle[]): Promise<void>
    {
        if (revision <= this._lifecycleRevision)
        {
            return;
        }
        this._lifecycleRevision = revision;
        this._lifecycle = updates;
        await this.mergeLifecycle();
    }

    private async _preparePresentations(
        metadata: ExtensionLifecycle[],
        sessionId: number,
        platform: TargetPlatform
    ): Promise<ReadonlyMap<string, ExtensionPresentation>>
    {
        // eslint-disable-next-line svelte/prefer-svelte-reactivity
        const prepared = new Map<string, ExtensionPresentation>();
        for (const extension of metadata)
        {
            const previous = this._presentationSession === sessionId
                ? this._presentations.get(extension.id)
                : undefined;
            if (
                previous?.matches(
                    extension.id,
                    extension.name,
                    extension.resourceScope,
                    platform,
                    extension.configuration?.contribution,
                    extension.commands
                )
            )
            {
                prepared.set(extension.id, previous);
                continue;
            }
            const bundle = extension.resourceScope
                ? await this.presentationLoader.resources.load({
                    surface: "settings",
                    sessionId,
                    scope: extension.resourceScope
                })
                : undefined;
            prepared.set(
                extension.id,
                new ExtensionPresentation(
                    extension.id,
                    extension.name,
                    extension.resourceScope,
                    bundle,
                    platform,
                    extension.configuration?.contribution,
                    extension.commands
                )
            );
        }
        return prepared;
    }

    private _observeConfiguration(extension: Pick<ExtensionSettings, "configuration" | "id">): void
    {
        const configuration = extension.configuration;
        if (!configuration)
        {
            return;
        }
        const existing = this._states[extension.id];
        if (existing)
        {
            existing.observeConfiguration(configuration);
            return;
        }
        const application = this._applications.current(extension.id);
        const previous = application?.result;
        const state = new ExtensionSettingsState(
            configuration,
            previous && previous.status !== "running" ? previous.error : null,
            async change =>
                this._serializeExtensionOp(extension.id, async () =>
                    _retryPendingOperation(async () =>
                    {
                        const update = await this._bridge.save({ extensionId: extension.id, ...change });
                        return this._applications.completion(update);
                    }, this._retryAbort?.signal))
        );
        if (application?.result.status === "running")
        {
            const resumed = this._serializeExtensionOp(
                extension.id,
                async () => this._applications.completion(application)
            );
            state.resumeConfiguration(application.key, resumed);
        }
        else if (application?.result.status === "completed")
        {
            state.observeConfiguration({ ...configuration, ...application.result });
        }
        this._states = { ...this._states, [extension.id]: state };
    }

    private _closed(): void
    {
        // Retain pending writes and failed edits across native closes; reloading can overwrite them.
        this.selectedState?.commitEdits();
        this._selection = "general";
        this._navigationRevision++;
        this._revealed = null;
        this._notification = null;
        this._onClearHighlight?.();
        this.search.update("");
        void this.ready();
    }
}

function _isOperationPendingError(error: unknown): boolean
{
    const parsed = settingsFailure(error);
    if ("kind" in parsed && parsed.kind === "host")
    {
        return parsed.code === "operationPending";
    }
    if ("cause" in parsed && parsed.cause.kind === "host")
    {
        return parsed.cause.code === "operationPending";
    }
    return false;
}

async function _retryPendingOperation<T>(operation: () => Promise<T>, signal?: AbortSignal): Promise<T>
{
    const maxAttempts = 3;
    for (let attempt = 1; attempt <= maxAttempts; attempt++)
    {
        if (signal?.aborted)
        {
            throw new DOMException("Settings operation aborted.", "AbortError");
        }
        try
        {
            return await operation();
        }
        catch (error)
        {
            if (attempt === maxAttempts || signal?.aborted || !_isOperationPendingError(error))
            {
                throw error;
            }
            await new Promise<void>((resolve, reject) =>
            {
                let timer: ReturnType<typeof setTimeout> | undefined;
                const onAbort = (): void =>
                {
                    clearTimeout(timer);
                    timer = undefined;
                    reject(new DOMException("Settings operation aborted.", "AbortError"));
                };
                timer = setTimeout(() =>
                {
                    timer = undefined;
                    signal?.removeEventListener("abort", onAbort);
                    resolve();
                }, 200);
                signal?.addEventListener("abort", onAbort, { once: true });
            });
        }
    }
    throw new Error("Settings operation retry limit exhausted.");
}
