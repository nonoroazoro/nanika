import { collectionWindow, itemAt, itemIndex, itemTop } from "../../ui/collection-window";
import { initialListItemCount } from "../../ui/list-loading";
import { RangeReadState } from "../../ui/RangeReadState.svelte";
import { scrollGeometry } from "../../ui/scroll-geometry";

import type { DetailView } from "../../generated/DetailView";
import type { ExtensionViewSnapshot } from "../../generated/ExtensionViewSnapshot";
import type { ListItem } from "../../generated/ListItem";
import type { ListSection } from "../../generated/ListSection";
import type { ListView } from "../../generated/ListView";
import type { TextPresentation } from "../../localization/TextPresentation";
import type { ViewInteraction } from "../../types/ViewInteraction";

/**
 * Live host props and element accessors consumed by {@link ExtensionListState}.
 */
export interface ExtensionListHost
{
    canLoadMore(): boolean;
    detailPane(): HTMLDivElement | null;
    listContainer(): HTMLDivElement | undefined;
    listPane(): HTMLDivElement | null;
    onEvent(event: ViewInteraction): Promise<number | null>;
    presentation(): TextPresentation;
    rowMeasure(): HTMLDivElement | undefined;
    snapshot(): ExtensionViewSnapshot;
    visible(): boolean;
}

interface SelectionState
{
    index: number;
    item: ListItem;
    presentation: TextPresentation;
    revision: number | null;
    token: number;
}

interface SettledPreviewState
{
    detail: DetailView | null;
    itemId: string | null;
    presentation: TextPresentation;
}

/**
 * Manages virtualized extension list geometry, optimistic selection, preview settling,
 * scroll anchor preservation, and range loading.
 */
export class ExtensionListState
{
    readonly rangeRead = new RangeReadState();

    scrollTop = $state(0);
    viewportHeight = $state(0);
    rowHeight = $state(52);
    headingHeight = $state(36);

    readonly list: ListView | null = $derived.by(() =>
    {
        const snapshot = this._host.snapshot();
        return snapshot.view.kind === "list" ? snapshot.view.list : null;
    });

    readonly items: ListItem[] = $derived(this.list?.sections.flatMap(section => section.items) ?? []);

    readonly selected: ListItem | null = $derived.by(() =>
    {
        return this._selection?.item ?? this.list?.selection?.item ?? null;
    });

    readonly selectedIndex: number | null = $derived.by(() =>
    {
        return this._selection?.index ?? this.list?.selection?.index ?? null;
    });

    readonly totalItems: number = $derived(
        this.list?.sections.reduce((sum, section) => sum + section.total, 0) ?? 0
    );

    readonly detailPending: boolean = $derived(
        this.list !== null && (this.selected?.id ?? null) !== (this.list.selection?.item.id ?? null)
    );

    readonly preview: { detail: DetailView | null; itemId: string | null; presentation: TextPresentation; } | null =
        $derived.by(() =>
        {
            return this.detailPending
                ? this._settledPreview
                : {
                    itemId: this.list?.selection?.item.id ?? null,
                    detail: this.list?.detail ?? null,
                    presentation: this._host.presentation()
                };
        });

    readonly detail: DetailView | null = $derived.by(() =>
    {
        const snapshot = this._host.snapshot();
        return snapshot.view.kind === "detail" ? snapshot.view.detail : this.preview?.detail ?? null;
    });

    readonly detailPresentation: TextPresentation = $derived.by(() =>
    {
        const snapshot = this._host.snapshot();
        const presentation = this._host.presentation();
        return snapshot.view.kind === "detail" ? presentation : this.preview?.presentation ?? presentation;
    });

    readonly actionPresentation: TextPresentation = $derived.by(() =>
    {
        const presentation = this._host.presentation();
        return this.list && this._selection ? this._selection.presentation : presentation;
    });

    readonly showSplit: boolean = $derived(
        this.list?.layout === "split" && (this.totalItems > 0 || this.list.has_more || this.detail !== null)
    );

    readonly sectionStarts: Array<{ index: number; top: number; }> = $derived.by(() =>
    {
        let index = 0;
        let top = 0;
        return this.list?.sections.map(section =>
        {
            const layout = { index, top };
            index += section.total;
            top += (section.title ? this.headingHeight : 0) + (section.total * this.rowHeight);
            return layout;
        }) ?? [];
    });

    readonly logicalHeight: number = $derived.by(() =>
    {
        const headings = this.list?.sections.filter(section => section.title).length ?? 0;
        return (this.totalItems * this.rowHeight) + (headings * this.headingHeight);
    });

    readonly geometry: ReturnType<typeof scrollGeometry> = $derived(
        scrollGeometry(this.logicalHeight, this.viewportHeight)
    );

    readonly logicalTop: number = $derived.by(() =>
    {
        return this._scrollAnchor?.physical === this.scrollTop
            ? Math.min(this._scrollAnchor.logical, Math.max(0, this.logicalHeight - this.viewportHeight))
            : this.geometry.logical(this.scrollTop);
    });

    readonly coordinateShift: number = $derived(this.geometry.coordinateShift(this.scrollTop, this.logicalTop));

    private readonly _host: ExtensionListHost;
    private _selection = $state<SelectionState | null>(null);
    private _settledPreview = $state.raw<SettledPreviewState | null>(null);
    // Native scroll positions are quantized. Preserve the exact logical destination until native input moves.
    private _scrollAnchor = $state<{ logical: number; physical: number; } | null>(null);
    private _pendingKeyboard = $state<{ collectionId: string; index: number; } | null>(null);
    private _selectionToken = 0;
    private _listScope: string | null = null;
    private _previousCollection: { id: string; scope: string; sections: ListSection[]; } | null = null;
    private _previousDetailItem: string | null | undefined;

    /**
     * Create list state bound to reactive ExtensionView props and pane measurements.
     * @param host Live prop and DOM accessors
     */
    constructor(host: ExtensionListHost)
    {
        this._host = host;
    }

    get hasPendingKeyboard(): boolean
    {
        return this._pendingKeyboard !== null;
    }

    /**
     * Retain only the latest settled detail preview when no selection transition is pending.
     */
    syncSettledPreview(): void
    {
        if (this.list && !this.detailPending)
        {
            this._settledPreview = {
                itemId: this.list.selection?.item.id ?? null,
                detail: this.list.detail,
                presentation: this._host.presentation()
            };
        }
    }

    /**
     * Reset scroll, selection, and range cache when route, search text, or filter changes.
     */
    syncScope(): void
    {
        const snapshot = this._host.snapshot();
        const scope = JSON.stringify([snapshot.routeId, this.list?.search_text, this.list?.filter?.selected_value]);
        if (this._listScope === null)
        {
            this._listScope = scope;
            return;
        }
        if (this._listScope !== scope)
        {
            this._listScope = scope;
            this._selection = null;
            this._settledPreview = null;
            this.scrollTop = 0;
            this._scrollAnchor = null;
            this._pendingKeyboard = null;
            this.rangeRead.reset();
            const pane = this._host.listPane();
            if (pane)
            {
                pane.scrollTop = 0;
            }
        }
    }

    /**
     * Clear optimistic selection once the host snapshot reaches the acknowledged revision.
     */
    reconcileRevision(): void
    {
        const snapshot = this._host.snapshot();
        if (this._selection && this._selection.revision !== null && snapshot.revision >= this._selection.revision)
        {
            this._selection = null;
        }
    }

    /**
     * Reset detail pane scroll only when moving to a distinct settled record.
     */
    syncDetailScroll(): void
    {
        const detailPane = this._host.detailPane();
        const item = this.preview?.itemId ?? null;
        if (detailPane && item !== this._previousDetailItem)
        {
            detailPane.scrollTop = 0;
            this._previousDetailItem = item;
        }
    }

    /**
     * Preserve anchor offset across paged collection replacements within the same search scope.
     * @param current Active list view snapshot, or `null` when viewing detail
     * @param routeId Active navigation route identifier
     */
    syncCollectionScroll(current: ListView | null, routeId: number): void
    {
        if (!current)
        {
            this._previousCollection = null;
            return;
        }
        const scope = JSON.stringify([routeId, current.search_text, current.filter?.selected_value]);
        const listPane = this._host.listPane();
        if (
            this._previousCollection && this._previousCollection.id !== current.collection_id
            && this._previousCollection.scope === scope && listPane && listPane.scrollTop > 0
        )
        {
            const anchor = this._previousCollection.sections.flatMap(section => section.items).find(item =>
            {
                return itemIndex(current.sections, item.id) !== null;
            });
            if (anchor)
            {
                const before = itemIndex(this._previousCollection.sections, anchor.id);
                const after = itemIndex(current.sections, anchor.id);
                if (before !== null && after !== null)
                {
                    const oldHeight = this._previousCollection.sections.reduce(
                        (height, section) =>
                            height + (section.total * this.rowHeight) + (section.title ? this.headingHeight : 0),
                        0
                    );
                    const oldTop = this._scrollAnchor?.physical === this.scrollTop
                        ? this._scrollAnchor.logical
                        : scrollGeometry(oldHeight, this.viewportHeight).logical(this.scrollTop);
                    const anchorShift = itemTop(current.sections, after, this.rowHeight, this.headingHeight)
                        - itemTop(this._previousCollection.sections, before, this.rowHeight, this.headingHeight);
                    this.scrollToLogical(oldTop + anchorShift);
                }
            }
        }
        this._previousCollection = { id: current.collection_id, scope, sections: current.sections };
    }

    /**
     * Request the visible item slice or resolve deferred keyboard navigation into range reads.
     */
    loadVisibleRange(): void
    {
        const list = this.list;
        const pane = this._host.listPane();
        if (
            !list || !pane || this.viewportHeight <= 0 || this.rowHeight <= 0 || !this._host.visible()
            || !this._host.canLoadMore()
        )
        {
            return;
        }
        if (this._pendingKeyboard && this._pendingKeyboard.collectionId !== list.collection_id)
        {
            this._pendingKeyboard = null;
        }
        const keyboard = this._pendingKeyboard?.index ?? null;
        if (keyboard !== null)
        {
            const item = itemAt(list.sections, keyboard);
            if (item)
            {
                this._pendingKeyboard = null;
                this.selectItem(item.id);
                this.revealItem(item.id);
                return;
            }
        }
        const range = collectionWindow(
            list.sections,
            this.logicalTop,
            this.viewportHeight,
            this.rowHeight,
            this.headingHeight
        );
        const append = list.has_more && range.offset + range.count >= range.total;
        if (!append && (range.total === 0 || (range.covered && keyboard === null)))
        {
            return;
        }
        const offset = keyboard === null ? range.offset : Math.max(0, keyboard - Math.floor(range.count / 2));
        const collectionId = list.collection_id;
        const key = JSON.stringify([collectionId, offset, range.count, list.has_more ? range.total : null]);
        void this.rangeRead.read(key, async () =>
        {
            return this._host.onEvent({
                kind: "listRangeChanged",
                collection_id: collectionId,
                offset,
                count: range.count
            });
        });
    }

    /**
     * Handle native wheel scrolling inside compressed virtual scroll tracks.
     * @param event Native wheel event from the list viewport
     */
    handleWheel(event: WheelEvent): void
    {
        if (event.ctrlKey || event.shiftKey || !event.cancelable || event.deltaY === 0)
        {
            return;
        }
        let unit = 1;
        if (event.deltaMode === WheelEvent.DOM_DELTA_LINE)
        {
            unit = this.rowHeight;
        }
        else if (event.deltaMode === WheelEvent.DOM_DELTA_PAGE)
        {
            unit = this.viewportHeight;
        }
        event.preventDefault();
        this.scrollToLogical(this.logicalTop + (event.deltaY * unit));
    }

    /**
     * Scroll the list viewport so the specified item row is completely visible.
     * @param id List item identifier
     */
    revealItem(id: string): void
    {
        const pane = this._host.listPane();
        if (!this.list || !pane)
        {
            return;
        }
        const index = itemIndex(this.list.sections, id);
        if (index === null)
        {
            return;
        }
        const top = itemTop(this.list.sections, index, this.rowHeight, this.headingHeight);
        const currentTop = this.logicalTop;
        const nextTop = top < currentTop ? top : Math.max(currentTop, top + this.rowHeight - pane.clientHeight);
        this.scrollToLogical(nextTop);
    }

    /**
     * Scroll directly to a logical pixel offset and record the quantized physical anchor.
     * @param top Desired logical offset in pixels
     */
    scrollToLogical(top: number): void
    {
        const pane = this._host.listPane();
        if (!pane)
        {
            return;
        }
        const logical = Math.max(0, Math.min(Math.max(0, this.logicalHeight - this.viewportHeight), top));
        pane.scrollTop = this.geometry.physical(logical);
        this.scrollTop = pane.scrollTop;
        this._scrollAnchor = { physical: this.scrollTop, logical };
    }

    /**
     * Advance keyboard selection by one step, deferring when the target index is not yet paged in.
     * @param delta Selection direction (`-1` for previous, `1` for next)
     */
    moveSelection(delta: -1 | 1): void
    {
        const list = this.list;
        if (!list || !this.totalItems)
        {
            return;
        }
        const index = this.selectedIndex ?? 0;
        const next = Math.max(0, Math.min(this.totalItems - 1, (this._pendingKeyboard?.index ?? index) + delta));
        if (next === index)
        {
            this._pendingKeyboard = null;
            return;
        }
        const item = itemAt(list.sections, next);
        if (item)
        {
            this._pendingKeyboard = null;
            this.selectItem(item.id);
            this.revealItem(item.id);
        }
        else
        {
            this._pendingKeyboard = { collectionId: list.collection_id, index: next };
        }
    }

    /**
     * Compute the minimum number of list items required to fill the current viewport height.
     */
    initialItemCount(): number
    {
        const container = this._host.listContainer();
        const measure = this._host.rowMeasure();
        if (!container || !measure)
        {
            throw new Error("List geometry is unavailable.");
        }
        // Measure even an empty result set; the probe uses the same token as collection rows.
        const style = getComputedStyle(container);
        const height = container.clientHeight - Number.parseFloat(style.paddingTop)
            - Number.parseFloat(style.paddingBottom);
        return initialListItemCount(height, measure.getBoundingClientRect().height);
    }

    /**
     * Record an optimistic list selection and notify the host extension runtime.
     * @param id Target item identifier
     */
    selectItem(id: string): void
    {
        this._pendingKeyboard = null;
        const token = ++this._selectionToken;
        const list = this.list;
        const item = this.items.find(candidate => candidate.id === id) ?? list?.selection?.item;
        const index = list ? itemIndex(list.sections, id) ?? list.selection?.index : null;
        if (!list || item?.id !== id || index === null || index === undefined)
        {
            return;
        }
        const selectedPresentation = this._host.presentation();
        this._selection = { item, index, revision: null, token, presentation: selectedPresentation };
        void this._host.onEvent({ kind: "selectionChanged", collection_id: list.collection_id, index }).then(
            revision =>
            {
                if (this._selection?.token === token)
                {
                    this._selection = revision === null
                        ? null
                        : { item, index, revision, token, presentation: selectedPresentation };
                }
            }
        );
    }

    /**
     * Handle native scroll position updates and clear quantized scroll anchors once native scroll drifts.
     * @param nextScrollTop New physical viewport scroll offset
     */
    onNativeScroll(nextScrollTop: number): void
    {
        this.scrollTop = nextScrollTop;
        if (this._scrollAnchor?.physical !== this.scrollTop)
        {
            this._scrollAnchor = null;
        }
    }
}
