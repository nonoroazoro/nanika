import { tick } from "svelte";

import { RootSearchState } from "./RootSearchState.svelte";
import { ConversationDraftStore } from "../bridge/ConversationDraftStore";
import { orderedViewEvents } from "../bridge/orderedViewEvents";
import { viewInputScheduler } from "../bridge/viewInputScheduler";
import { ExtensionPresentation } from "../localization/ExtensionPresentation";
import { operationErrorText, operationFailure as retainOperationFailure } from "../localization/operation-errors";
import { PresentationLoader } from "../localization/PresentationLoader.svelte";
import { prepareRootPresentation } from "../localization/root-presentation";
import { localization } from "../localization/state.svelte";
import { TextPresentation } from "../localization/TextPresentation";
import { viewFields } from "../localization/view-fields";
import { settingsErrorText, settingsFailure } from "../settings/error-presentation";
import { syntaxService } from "../syntax/service";
import { confirmActionInvocation } from "../ui/action-confirmation";
import { uiActivity } from "../ui/activity";
import { confirmationPending } from "../ui/confirmation";

import type { LauncherMenuHost } from "./LauncherMenuHost";
import type { NanikaBridge } from "../bridge/NanikaBridge";
import type { SearchObservation } from "../development/SearchObservation";
import type { ApplicationSnapshot } from "../generated/ApplicationSnapshot";
import type { ConfigurationMenu } from "../generated/ConfigurationMenu";
import type { ContextMenuRequest } from "../generated/ContextMenuRequest";
import type { LocalizationResourceRequest } from "../generated/LocalizationResourceRequest";
import type { LocalizedMessage } from "../generated/LocalizedMessage";
import type { OperationError } from "../generated/OperationError";
import type { SearchResult } from "../generated/SearchResult";
import type { ViewEventReceipt } from "../generated/ViewEventReceipt";
import type { SettingsError } from "../settings/SettingsError";
import type { NavigationSnapshot } from "../types/NavigationSnapshot";
import type { ReadResultsRequest } from "../types/ReadResultsRequest";
import type { RootPresentation } from "../types/RootPresentation";
import type { RootSearchSnapshot } from "../types/RootSearchSnapshot";
import type { ViewInteraction } from "../types/ViewInteraction";

type LauncherResourceRequest = Extract<LocalizationResourceRequest, { surface: "launcher"; }>;

interface SessionCallbacks
{
    observeSearch?: (requestId: number, stage: SearchObservation["stage"]) => void;
    onDeactivate?: () => void;
    onRouteChange?: () => void;
    onSearchCommitted?: () => Promise<void>;
}

/**
 * Coordinates the Launcher session lifecycle, search queries, resource preparation,
 * navigation updates, and view input scheduling behind the {@link NanikaBridge} seam.
 */
export class LauncherSession implements LauncherMenuHost
{
    readonly conversationDrafts = new ConversationDraftStore();
    readonly presentationLoader: PresentationLoader<LauncherResourceRequest>;
    readonly rootSearchState = new RootSearchState({
        navigation: { revision: 0, routeIds: [], current: null, error: null },
        sessionId: 0,
        localization: { preference: "system", locale: "en", revision: 0 },
        requestId: 0,
        revision: 0,
        query: "",
        results: [],
        resultRevision: 0,
        resultOffset: 0,
        totalResults: 0,
        phase: "searching",
        error: null,
        textInvalidations: [],
        pendingExtensions: [],
        warnings: []
    });

    readonly queryErrorText: string | null = $derived.by(() =>
    {
        if (!this._queryFailure)
        {
            return null;
        }
        return "kind" in this._queryFailure
            ? operationErrorText(this._queryFailure, localization.locale, value => localization.text(value))
            : localization.text(this._queryFailure);
    });

    readonly navigationError: string | null = $derived.by(() =>
    {
        return this._navigation.error
            ? operationErrorText(
                retainOperationFailure(this._navigation.error, "invocationFailed"),
                localization.locale,
                value => localization.text(value)
            )
            : null;
    });

    readonly operationErrorText: string | null = $derived.by(() =>
    {
        return this._operationFailure === null
            ? null
            : settingsErrorText(this._operationFailure, localization.locale, value => localization.text(value));
    });

    readonly viewError: string | null = $derived.by(() =>
    {
        return this._viewInputError
            ? localization.text(this._viewInputError)
            : this.operationErrorText ?? this.navigationError;
    });

    readonly viewScope: string = $derived.by(() =>
    {
        const current = this._navigation.current;
        return JSON.stringify([this._application?.sessionId ?? 0, current?.extensionId, current?.instanceId]);
    });

    private readonly _bridge: NanikaBridge;
    private _callbacks: SessionCallbacks;
    private readonly _submitViewEvent: ReturnType<typeof orderedViewEvents>;
    private readonly _viewInput = viewInputScheduler();

    private _application = $state<ApplicationSnapshot | null>(null);
    private _viewPresentation = $state.raw<ExtensionPresentation | null>(null);
    private _viewTexts = $state.raw<TextPresentation | null>(null);
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    private _rootPresentations = $state.raw<ReadonlyMap<string, RootPresentation>>(new Map());
    private _presentationInstance: number | null = null;
    private _presentationSession: number | null = null;
    private _pendingPresentation = $state.raw<RootSearchSnapshot | null>(null);
    private _failure = $state<OperationError | null>(null);
    private _startupFailed = $state(false);
    private _queryFailure = $state<LocalizedMessage | OperationError | null>(null);
    private _invoking = $state(false);
    private _configurationPending = $state(false);
    private _operationFailure = $state<SettingsError | null>(null);
    // A completed empty view survives pending queries just like a completed list.
    private _hasCompletedSearch = $state(false);
    private _navigation = $state.raw<NavigationSnapshot>({
        revision: 0,
        routeIds: [],
        current: null,
        error: null
    });

    private _pendingInvocationRevision = $state<number | null>(null);
    private _latestRequestId = $state(0);
    private _viewPending = $state(false);
    private _viewCanLoadMore = $state(false);
    private _viewQuery = $state("");
    private _viewInputError = $state<LocalizedMessage | null>(null);
    private _viewOperation = 0;
    private _desiredQuery = "";
    private _lastRevision = 0;
    private _pendingRootSearch: RootSearchSnapshot | null = null;
    private _deferredRootSearch: RootSearchSnapshot | null = null;
    private _presentationVisible = false;
    private _disposed = false;

    /**
     * Create a session controller bound to a host bridge implementation.
     * @param bridge Runtime launcher bridge seam
     * @param callbacks Optional lifecycle and instrumentation hooks
     */
    constructor(bridge: NanikaBridge, callbacks: SessionCallbacks = {})
    {
        this._bridge = bridge;
        this._callbacks = callbacks;
        this.presentationLoader = new PresentationLoader(async request => this._bridge.readResources(request));
        this._submitViewEvent = orderedViewEvents(
            async request => this._bridge.viewEvent(request),
            async (request, actionId, confirmed) => this._bridge.invokeContextMenu(request, actionId, confirmed)
        );
    }

    get application(): ApplicationSnapshot | null
    {
        return this._application;
    }

    get viewPresentation(): ExtensionPresentation | null
    {
        return this._viewPresentation;
    }

    get viewTexts(): TextPresentation | null
    {
        return this._viewTexts;
    }

    get rootPresentations(): ReadonlyMap<string, RootPresentation>
    {
        return this._rootPresentations;
    }

    get failure(): OperationError | null
    {
        return this._failure;
    }

    get startupFailed(): boolean
    {
        return this._startupFailed;
    }

    get configurationPending(): boolean
    {
        return this._configurationPending;
    }

    get operationFailure(): SettingsError | null
    {
        return this._operationFailure;
    }

    get hasCompletedSearch(): boolean
    {
        return this._hasCompletedSearch;
    }

    get navigation(): NavigationSnapshot
    {
        return this._navigation;
    }

    get rootSearch(): RootSearchSnapshot
    {
        return this.rootSearchState.snapshot;
    }

    get canRetryPresentation(): boolean
    {
        return this._pendingPresentation !== null;
    }

    get disposed(): boolean
    {
        return this._disposed;
    }

    get viewCanLoadMore(): boolean
    {
        return this._viewCanLoadMore;
    }

    get viewQuery(): string
    {
        return this._viewQuery;
    }

    get viewBusy(): boolean
    {
        return this._viewPending || this._configurationPending || this._viewInputError !== null;
    }

    get rootBusy(): boolean
    {
        return this._invoking || this._pendingInvocationRevision !== null || !this._application
            || this.rootSearch.requestId !== this._latestRequestId || this.rootSearch.phase !== "ready";
    }

    /**
     * Attach menu deactivation and route-change observers after controller construction.
     * @param callbacks Deactivation and navigation route transition callbacks
     */
    observeNavigationLifecycle(callbacks: Pick<SessionCallbacks, "onDeactivate" | "onRouteChange">): void
    {
        this._callbacks = { ...this._callbacks, ...callbacks };
    }

    /**
     * Subscribe to window visibility and open the backend launcher session.
     */
    mount(): () => void
    {
        const stopActivity = uiActivity.subscribe(activity =>
        {
            this._presentationVisible = activity.visible;
            if (!activity.visible)
            {
                if (
                    this.presentationLoader.preparing && this._pendingPresentation
                    && (!this._deferredRootSearch
                        || this._pendingPresentation.revision > this._deferredRootSearch.revision)
                )
                {
                    this._deferredRootSearch = this._pendingPresentation;
                }
                // Retire in-flight preparation as well as later hidden publications.
                this.presentationLoader.cancel();
            }
            else if (this._deferredRootSearch)
            {
                const latest = this._deferredRootSearch;
                this._deferredRootSearch = null;
                void this.updateRootSearch(latest).catch(error =>
                {
                    this.fail(error);
                });
            }
            if (!activity.visible || !activity.focused)
            {
                this._callbacks.onDeactivate?.();
            }
        });
        void (async () =>
        {
            try
            {
                const initial = await this._bridge.openSession(
                    async snapshot => this.updateRootSearch(snapshot),
                    error =>
                    {
                        this.fail(error);
                    }
                );
                if (this._disposed)
                {
                    await this._bridge.closeSession(initial.sessionId);
                    return;
                }
                localization.initialize(initial.sessionId, initial.localization, initial.platform);
                this._application = initial;
                const pending = this._pendingRootSearch;
                this._pendingRootSearch = null;
                if (pending)
                {
                    await this.updateRootSearch(pending);
                }
                if (this._latestRequestId > 0)
                {
                    await this._submitQuery(this._latestRequestId, this._desiredQuery);
                }
            }
            catch (error)
            {
                this.fail(error);
            }
        })();
        return () =>
        {
            stopActivity();
            this._disposed = true;
            this.presentationLoader.cancel();
            if (this._application)
            {
                syntaxService.suspend();
                syntaxService.cache.clear();
                void this._bridge.closeSession(this._application.sessionId).catch(console.error);
            }
        };
    }

    /**
     * Record a fatal launcher or runtime error.
     * @param error Underlying transport or rendering error
     * @param startup Whether the failure occurred during runtime startup
     */
    fail(error: unknown, startup = false): void
    {
        if (this._disposed)
        {
            return;
        }
        this._failure = retainOperationFailure(error, startup ? "runtimeStartupFailed" : "runtimeUnavailable");
        this._startupFailed = startup;
        this._observeSearch(this._latestRequestId, "failed");
        console.error("Search failed", error);
    }

    /**
     * Publish a new Root Search query.
     * @param query Current search input text
     */
    async publishQuery(query: string): Promise<void>
    {
        this._operationFailure = null;
        const requestId = ++this._latestRequestId;
        this._observeSearch(requestId, "input");
        this._desiredQuery = query;
        this._queryFailure = null;
        await this._submitQuery(requestId, query);
    }

    /**
     * Activate a Root Search result action, prompting for confirmation when declared.
     * @param result Target candidate from the currently ready search window
     * @param actionId Action identifier on the candidate
     * @param invocation Default activation or explicit secondary action choice
     * @param menuOpen Whether a menu is currently intercepting activation
     */
    async invokeCandidate(
        result: SearchResult,
        actionId: string,
        invocation: "default" | "explicit",
        menuOpen: boolean
    ): Promise<void>
    {
        const action = result.actions.find(item => item.id === actionId && item.enabled);
        if (
            !action || !this.rootSearch.results.includes(result) || menuOpen || confirmationPending()
            || this._invoking || this._pendingInvocationRevision !== null || !this._application
            || this.rootSearch.requestId !== this._latestRequestId || this.rootSearch.phase !== "ready"
            || (invocation === "default"
                && (actionId !== result.actionId || (!action.confirmation_title && !action.allow_default_execution)))
        )
        {
            return;
        }
        try
        {
            this._invoking = true;
            this._operationFailure = null;
            const request = {
                sessionId: this._application.sessionId,
                requestId: this.rootSearch.requestId,
                resultRevision: this.rootSearch.resultRevision,
                extensionId: result.extensionId,
                entryId: result.entryId,
                actionId,
                invocation: action.confirmation_title ? "confirmed" as const : invocation
            };
            const prepared = this._rootPresentations.get(result.extensionId)?.presentation;
            let confirmedInvocation: "confirmed" | "default" | "explicit" | null;
            let disableConfirmation = false;
            if (action.confirmation_title)
            {
                if (!prepared)
                {
                    return;
                }
                const decision = await confirmActionInvocation({
                    action,
                    confirmationTitle: action.confirmation_title,
                    presentation: prepared,
                    locale: () => localization.locale,
                    icon: result.icon,
                    authorize: () =>
                        !this._disposed && this.rootSearch.phase === "ready"
                        && this.rootSearch.requestId === request.requestId
                        && this.rootSearch.resultRevision === request.resultRevision
                        && this._application?.sessionId === request.sessionId
                });
                confirmedInvocation = decision?.invocation ?? null;
                disableConfirmation = decision?.disableConfirmation ?? false;
            }
            else
            {
                confirmedInvocation = invocation;
            }
            if (!confirmedInvocation)
            {
                return;
            }
            const revision = await this._bridge.invokeCandidate({
                ...request,
                invocation: confirmedInvocation,
                ...(disableConfirmation ? { disableConfirmation: true } : {})
            });
            if (this._navigation.revision < revision)
            {
                this._pendingInvocationRevision = Math.max(this._pendingInvocationRevision ?? 0, revision);
            }
        }
        catch (error)
        {
            console.error("Action failed", error);
            this._operationFailure = retainOperationFailure(error, "invocationUnconfirmed");
        }
        finally
        {
            this._invoking = false;
        }
    }

    /**
     * Invoke a context-menu action on a Root Search candidate, serializing against navigation updates.
     * @param request Frozen menu target metadata
     * @param actionId Invoked action identifier
     * @param confirmed Whether confirmation was already accepted by the user
     */
    async invokeCandidateFromMenu(
        request: ContextMenuRequest,
        actionId: string,
        confirmed: boolean,
        disableConfirmation = false
    ): Promise<void>
    {
        if (this._invoking || this._pendingInvocationRevision !== null)
        {
            return;
        }
        this._invoking = true;
        this._operationFailure = null;
        try
        {
            const receipt = await this._bridge.invokeContextMenu(request, actionId, confirmed, disableConfirmation);
            if (receipt && this._navigation.revision < receipt.navigationRevision)
            {
                this._pendingInvocationRevision = Math.max(
                    this._pendingInvocationRevision ?? 0,
                    receipt.navigationRevision
                );
            }
        }
        catch (error)
        {
            console.error("Action failed", error);
            this._operationFailure = retainOperationFailure(error, "invocationUnconfirmed");
        }
        finally
        {
            this._invoking = false;
        }
    }

    /**
     * Reconcile an incoming Channel snapshot, deferring presentation while hidden.
     * @param next Authoritative snapshot published over the session Channel
     */
    async updateRootSearch(next: RootSearchSnapshot): Promise<void>
    {
        if (this._disposed)
        {
            return;
        }
        if (!this._application)
        {
            this._pendingRootSearch = next;
            return;
        }
        if (next.sessionId !== this._application.sessionId || next.revision <= this._lastRevision)
        {
            return;
        }
        for (const notice of next.textInvalidations)
        {
            const scope = JSON.stringify([next.sessionId, notice.extensionId, notice.instanceId]);
            if (notice.text.documents === null)
            {
                syntaxService.invalidate(scope);
            }
            else
            {
                for (const id of notice.text.documents)
                {
                    syntaxService.invalidate(scope, id);
                }
            }
        }
        if (!this._presentationVisible)
        {
            // Every invalidation above still applies before the transport acknowledges
            // this update. Only presentation is coalesced, never native task execution.
            if (!this._deferredRootSearch || next.revision > this._deferredRootSearch.revision)
            {
                this._deferredRootSearch = next;
            }
            return;
        }
        const localizationChanged = localization.accept(next.sessionId, next.localization);
        const pending = this._pendingPresentation;
        if (
            localizationChanged && this.presentationLoader.error
            && next.requestId === pending?.requestId && next.resultRevision === pending.resultRevision
            && next.resultOffset === pending.resultOffset && next.totalResults === pending.totalResults
            && next.results === pending.results && next.phase === pending.phase
            && next.navigation.revision === pending.navigation.revision
        )
        {
            // A locale-only update must not retry failed resource work or replace the coherent UI.
            // Retain its newer transport revision for an explicit retry of the same presentation.
            this._pendingPresentation = next;
            return;
        }
        const current = next.navigation.revision > this._navigation.revision
            ? next.navigation.current
            : this._navigation.current;
        const session = this._application;
        this._pendingPresentation = next;
        await this.presentationLoader.run(async (resources, isCurrent) =>
        {
            let prepared = this._viewPresentation;
            if (
                current && (
                    this._presentationSession !== session.sessionId
                    || this._presentationInstance !== current.instanceId
                    || !prepared?.matches(
                        current.extensionId,
                        current.extensionName,
                        current.resourceScope,
                        session.platform
                    )
                )
            )
            {
                const bundle = current.resourceScope
                    ? await resources.load({
                        surface: "launcher",
                        sessionId: session.sessionId,
                        instanceId: current.instanceId,
                        scope: current.resourceScope
                    })
                    : undefined;
                prepared = new ExtensionPresentation(
                    current.extensionId,
                    current.extensionName,
                    current.resourceScope,
                    bundle,
                    session.platform
                );
            }
            const viewChanged = Boolean(
                current && (current.view !== this._navigation.current?.view || !this._viewTexts
                    || prepared !== this._viewPresentation)
            );
            const preparedViewTexts = current && viewChanged
                ? new TextPresentation(prepared?.resources, session.platform, viewFields(current.view))
                : this._viewTexts;
            const resultsChanged = next.results !== this.rootSearch.results
                || next.sessionId !== this.rootSearch.sessionId;
            const shouldRefreshRoots = next.phase === "ready"
                && next.requestId === this._latestRequestId && resultsChanged;
            // Searching retains the previous rows, so their resource owners must remain retained too.
            const preparedRootPresentation = shouldRefreshRoots
                ? await prepareRootPresentation(next.results, session, this._rootPresentations, resources)
                : this._rootPresentations;
            if (this._disposed || !isCurrent() || this._application?.sessionId !== session.sessionId)
            {
                return undefined;
            }
            return { prepared, preparedViewTexts, preparedRootPresentation };
        }, ({ prepared, preparedViewTexts, preparedRootPresentation }) =>
        {
            this._viewPresentation = current ? prepared : null;
            this._viewTexts = current ? preparedViewTexts : null;
            this._presentationInstance = current?.instanceId ?? null;
            this._presentationSession = session.sessionId;
            this._pendingPresentation = null;
            this._lastRevision = next.revision;
            this._updateNavigation(next.navigation);
            if (next.requestId !== this._latestRequestId)
            {
                return;
            }
            if (next.phase === "error")
            {
                this.fail(next.error ?? { kind: "host", code: "runtimeStartupFailed" }, true);
                return;
            }
            // Commit root presentations and matching results in the same synchronous tick so
            // intermediate reactive reads never see narrowed presentations with stale rows.
            this._rootPresentations = preparedRootPresentation;
            // Keep the last coherent list noninteractive until Rust can validate the new results.
            if (next.phase === "ready")
            {
                this._hasCompletedSearch = true;
                this._observeSearch(next.requestId, "received");
            }
            this.rootSearchState.accept(next);
            if (import.meta.env.DEV && next.phase === "ready")
            {
                const notifyCommit = this._callbacks.onSearchCommitted ?? tick;
                void notifyCommit().then(() =>
                {
                    if (
                        !this._disposed && next.requestId === this._latestRequestId
                        && next.revision === this._lastRevision
                    )
                    {
                        this._observeSearch(next.requestId, "committed");
                    }
                });
            }
        });
    }

    /**
     * Queue a view search change and immediately dispatch when the scheduler permits.
     * @param text Next search text in the active list view
     * @param minimumItems Requested visible range size
     */
    changeViewQuery(text: string, minimumItems: number): void
    {
        this._viewInput.query(text, minimumItems);
        this._reconcileViewInput();
    }

    /**
     * Signal view resumption after transient loading or visibility suspension.
     */
    resumeView(): void
    {
        this._viewInput.resume();
        this._reconcileViewInput();
    }

    /**
     * Dispatch a view interaction or back navigation through the ordered event queue.
     * @param event View event payload, or `null` to navigate back
     * @param options Optional priority flag bypassing normal FIFO queuing
     */
    async sendViewEvent(event: ViewInteraction | null, options?: { priority?: boolean; }): Promise<number | null>
    {
        const current = this._navigation.current;
        if (!this._application || !current)
        {
            return null;
        }
        const request = {
            sessionId: this._application.sessionId,
            routeId: current.routeId,
            revision: current.revision,
            operation: event === null ? { kind: "back" as const } : { kind: "event" as const, event }
        };
        return this._runViewInput(event, async () => this._submitViewEvent.event(request, options));
    }

    /**
     * Dispatch a frozen context-menu invocation within the view input barrier.
     * @param request Captured menu target and route revision
     * @param actionId Invoked action identifier
     * @param confirmed Whether the user confirmed a confirmation prompt
     */
    async sendViewMenuEvent(
        request: ContextMenuRequest,
        actionId: string,
        confirmed: boolean
    ): Promise<number | null>
    {
        const itemId = request.target.kind === "view" ? request.target.itemId : null;
        return this._runViewInput(
            {
                kind: "actionInvoked",
                item_id: itemId,
                action_id: actionId,
                invocation: confirmed ? "confirmed" : "explicit"
            },
            async () => this._submitViewEvent.menu(request, actionId, confirmed)
        );
    }

    /**
     * Fetch context menu actions for the active menu request while managing operation error state.
     * @param request Host context menu request descriptor
     * @param isCurrent Guard determining whether failure remains relevant to the caller
     */
    async readContextMenu(
        request: Parameters<NanikaBridge["readContextMenu"]>[0],
        isCurrent: () => boolean = () => true
    ): Promise<Awaited<ReturnType<NanikaBridge["readContextMenu"]>> | null>
    {
        this._operationFailure = null;
        try
        {
            return await this._bridge.readContextMenu(request);
        }
        catch (error)
        {
            if (isCurrent())
            {
                this._operationFailure = settingsFailure(error);
            }
            return null;
        }
    }

    /**
     * Fetch extension configuration menu items while managing operation error state.
     * @param request Extension configuration menu request descriptor
     * @param isCurrent Guard determining whether failure remains relevant to the caller
     */
    async readConfigurationMenu(
        request: Parameters<NanikaBridge["readConfigurationMenu"]>[0],
        isCurrent: () => boolean = () => true
    ): Promise<ConfigurationMenu | null>
    {
        this._operationFailure = null;
        try
        {
            return await this._bridge.readConfigurationMenu(request);
        }
        catch (error)
        {
            if (isCurrent())
            {
                this._operationFailure = settingsFailure(error);
            }
            return null;
        }
    }

    /**
     * Execute a configuration menu action only while its owning session, route, and instance stay active.
     * @param request Frozen extension menu target metadata
     * @param operation Encoded configuration action payload
     */
    async invokeConfigurationMenuAction(
        request: Parameters<NanikaBridge["invokeConfigurationMenu"]>[0],
        operation: Parameters<NanikaBridge["invokeConfigurationMenu"]>[1]
    ): Promise<boolean>
    {
        const isCurrentRoute = (): boolean =>
        {
            const current = this._navigation.current;
            return !this._disposed
                && this._application?.sessionId === request.sessionId
                && current?.routeId === request.routeId
                && current.instanceId === request.instanceId;
        };
        if (this._configurationPending || !isCurrentRoute())
        {
            return false;
        }
        this._configurationPending = true;
        this._operationFailure = null;
        try
        {
            await this._bridge.invokeConfigurationMenu(request, operation);
            return true;
        }
        catch (error)
        {
            if (isCurrentRoute())
            {
                this._operationFailure = settingsFailure(error);
            }
            return true;
        }
        finally
        {
            this._configurationPending = false;
        }
    }

    /**
     * Execute one empty-view configuration action (directory picker or Settings navigation).
     */
    async configureView(): Promise<void>
    {
        const current = this._navigation.current;
        const configuration = current?.view.kind === "list" ? current.view.list.empty_configuration : undefined;
        if (!this._application || !current || !configuration || this._configurationPending)
        {
            return;
        }
        this._configurationPending = true;
        this._operationFailure = null;
        const sessionId = this._application.sessionId;
        try
        {
            if (configuration.directoryKey)
            {
                await this._bridge.invokeConfigurationMenu(
                    { sessionId, routeId: current.routeId, instanceId: current.instanceId },
                    { kind: "pickDirectory", key: configuration.directoryKey }
                );
            }
            else
            {
                await this.openSettings(current.extensionId);
            }
        }
        catch (error)
        {
            if (this._application?.sessionId === sessionId && this._navigation.current?.routeId === current.routeId)
            {
                this._operationFailure = settingsFailure(error);
            }
        }
        finally
        {
            this._configurationPending = false;
        }
    }

    /**
     * Open the Settings window, optionally scrolled to a specific extension page.
     * @param extensionId Optional extension identifier to select on open
     */
    async openSettings(extensionId?: string): Promise<void>
    {
        this._operationFailure = null;
        try
        {
            await this._bridge.openSettings(extensionId);
        }
        catch (error)
        {
            this._operationFailure = settingsFailure(error);
        }
    }

    /**
     * Re-run preparation for the latest presentation snapshot that failed to load.
     */
    retryPresentation(): void
    {
        if (this._pendingPresentation)
        {
            void this.updateRootSearch(this._pendingPresentation).catch(error =>
            {
                this.fail(error);
            });
        }
    }

    /**
     * Read the active OS keyboard layout map for physical action shortcut resolution.
     */
    async readKeyboardLayout(): ReturnType<NanikaBridge["readKeyboardLayout"]>
    {
        return this._bridge.readKeyboardLayout();
    }

    /**
     * Open or reveal a validated local file link within the active launcher session.
     * @param target Local file URL or absolute filesystem path
     */
    async openLocalFile(target: string): Promise<void>
    {
        const sessionId = this._application?.sessionId ?? null;
        if (sessionId === null)
        {
            throw new Error("Cannot open local file without an active launcher session.");
        }
        await this._bridge.openLocalFile({ sessionId, target });
    }

    /**
     * Record a recoverable launcher menu or command operation failure.
     * @param error Rejection or error value
     */
    reportOperationFailure(error: unknown): void
    {
        this._operationFailure = settingsFailure(error);
    }

    /**
     * Request a paginated slice of Root Search results from the host.
     * @param request Bounded range read descriptor
     */
    readResults(request: ReadResultsRequest): void
    {
        void this._bridge.readResults(request).catch(error =>
        {
            this.fail(error);
        });
    }

    /**
     * Ask the host to hide the Launcher window.
     */
    dismissLauncher(): void
    {
        this._bridge.dismissLauncher().catch(error =>
        {
            this.fail(error);
        });
    }

    /**
     * Look up an extension's prepared presentation in the active Root Search window.
     * @param extensionId Owning extension identifier
     */
    rootPresentation(extensionId: string): RootPresentation | undefined
    {
        return this._rootPresentations.get(extensionId);
    }

    private async _runViewInput(
        event: ViewInteraction | null,
        submit: () => Promise<ViewEventReceipt | null>
    ): Promise<number | null>
    {
        const operation = ++this._viewOperation;
        const blocking = this._viewInput.begin(event);
        let receipt: ViewEventReceipt | null = null;
        this._reconcileViewInput();
        this._operationFailure = null;
        try
        {
            receipt = await submit();
            return receipt?.viewRevision ?? null;
        }
        catch (error)
        {
            if (operation === this._viewOperation)
            {
                console.error("View operation failed", error);
                this._operationFailure = retainOperationFailure(error, "viewOperationUnconfirmed");
            }
            return null;
        }
        finally
        {
            this._viewInput.complete(blocking, receipt);
            this._reconcileViewInput();
        }
    }

    private _updateNavigation(next: NavigationSnapshot): void
    {
        if (next.revision <= this._navigation.revision)
        {
            return;
        }
        if (next.error)
        {
            console.error("View operation failed", next.error);
        }
        if (this._pendingInvocationRevision !== null && next.revision >= this._pendingInvocationRevision)
        {
            this._pendingInvocationRevision = null;
        }
        if (
            next.current?.routeId !== this._navigation.current?.routeId
            || next.current?.instanceId !== this._navigation.current?.instanceId
        )
        {
            this._callbacks.onRouteChange?.();
            this._operationFailure = null;
        }
        this.conversationDrafts.retain(next.routeIds);
        this._navigation = next;
        this._viewInput.update(next);
        this._reconcileViewInput();
    }

    private _reconcileViewInput(): void
    {
        this._viewPending = this._viewInput.busy;
        this._viewCanLoadMore = this._viewInput.canLoadMore;
        this._viewQuery = this._viewInput.queryText;
        this._viewInputError = this._viewInput.inputError;
        if (this._disposed || !this._application)
        {
            return;
        }
        const next = this._viewInput.takeNext();
        if (next)
        {
            void this.sendViewEvent(next);
        }
    }

    private async _submitQuery(requestId: number, query: string): Promise<void>
    {
        if (!this._application)
        {
            return;
        }
        if (Array.from(query).length > this._application.maxQueryChars)
        {
            this._queryFailure = {
                message: "search-input-too-long",
                args: { maximum: this._application.maxQueryChars }
            };
            this._observeSearch(requestId, "rejected");
            return;
        }
        try
        {
            // RPC only acknowledges submission; search state arrives independently through the Channel.
            await this._bridge.publishQuery({ sessionId: this._application.sessionId, requestId, query });
        }
        catch (error)
        {
            if (requestId === this._latestRequestId)
            {
                console.error("Search query could not be submitted", error);
                this._queryFailure = retainOperationFailure(error, "searchSubmissionFailed");
                this._observeSearch(requestId, "rejected");
            }
        }
    }

    private _observeSearch(requestId: number, stage: SearchObservation["stage"]): void
    {
        if (this._callbacks.observeSearch)
        {
            this._callbacks.observeSearch(requestId, stage);
            return;
        }
        if (import.meta.env.DEV && typeof document !== "undefined")
        {
            document.dispatchEvent(
                new CustomEvent<SearchObservation>("nanika:search-observation", {
                    detail: { requestId, stage, time: performance.now() }
                })
            );
        }
    }
}
