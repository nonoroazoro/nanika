import { expect, test, vi } from "vitest";

import { ExtensionListState } from "../../../src/components/extensions/ExtensionListState.svelte";
import { TextPresentation } from "../../../src/localization/TextPresentation";

import type { ExtensionListHost } from "../../../src/components/extensions/ExtensionListState.svelte";
import type { ExtensionViewSnapshot } from "../../../src/generated/ExtensionViewSnapshot";
import type { ListItem } from "../../../src/generated/ListItem";
import type { ListView } from "../../../src/generated/ListView";

test("tracks optimistic selection, resets scope changes, and reconciles revisions", async () =>
{
    let currentSnapshot = _snapshot({
        revision: 1,
        list: _listView("col-1", "query-a", [_item("a"), _item("b")], 2)
    });
    const fakePane = { scrollTop: 120, clientHeight: 200 } as HTMLDivElement;
    const onEvent = vi.fn<ExtensionListHost["onEvent"]>().mockResolvedValue(3);
    const presentation = new TextPresentation(undefined, "macos", []);

    const state = new ExtensionListState({
        canLoadMore: () => true,
        detailPane: () => null,
        listContainer: () => undefined,
        listPane: () => fakePane,
        onEvent,
        presentation: () => presentation,
        rowMeasure: () => undefined,
        snapshot: () => currentSnapshot,
        visible: () => true
    });

    state.viewportHeight = 200;
    state.rowHeight = 50;
    state.headingHeight = 30;
    state.syncScope();

    state.selectItem("b");
    expect(state.selected?.id).toBe("b");
    expect(state.detailPending).toBe(true);

    await vi.waitFor(() =>
    {
        expect(onEvent).toHaveBeenCalledWith({
            kind: "selectionChanged",
            collection_id: "col-1",
            index: 1
        });
    });

    // Lower snapshot revision must retain the optimistic selection before revision 3 arrives.
    currentSnapshot = _snapshot({
        revision: 2,
        list: {
            ..._listView("col-1", "query-a", [_item("a"), _item("b")], 2),
            selection: { index: 0, item: _item("a") }
        }
    });
    state.reconcileRevision();
    expect(state.selected?.id).toBe("b");
    expect(state.detailPending).toBe(true);

    // Updating to revision >= 3 clears optimistic selection cleanly.
    currentSnapshot = _snapshot({
        revision: 3,
        list: {
            ..._listView("col-1", "query-a", [_item("a"), _item("b")], 2),
            selection: { index: 1, item: _item("b") }
        }
    });
    state.reconcileRevision();
    expect(state.detailPending).toBe(false);
    expect(state.selected?.id).toBe("b");

    // Changing search text resets scrollTop and clears settled state.
    state.scrollTop = 120;
    currentSnapshot = _snapshot({
        revision: 4,
        list: _listView("col-1", "query-b", [_item("a")], 1)
    });
    state.syncScope();
    expect(state.scrollTop).toBe(0);
    expect(fakePane.scrollTop).toBe(0);
    expect(state.hasPendingKeyboard).toBe(false);
});

test("preserves anchor offset across collection replacements and requests uncovered visible slices", () =>
{
    const initialItems = [_item("a"), _item("b"), _item("c")];
    const replacementItems = [_item("x"), _item("a"), _item("b"), _item("c")];
    let currentList = _listView("col-1", "", initialItems, 20, false, 0);
    let currentSnapshot = _snapshot({ revision: 1, list: currentList });
    const fakePane = { scrollTop: 50, clientHeight: 150 } as HTMLDivElement;
    const onEvent = vi.fn<ExtensionListHost["onEvent"]>().mockResolvedValue(2);
    const presentation = new TextPresentation(undefined, "macos", []);

    const state = new ExtensionListState({
        canLoadMore: () => true,
        detailPane: () => null,
        listContainer: () => undefined,
        listPane: () => fakePane,
        onEvent,
        presentation: () => presentation,
        rowMeasure: () => undefined,
        snapshot: () => currentSnapshot,
        visible: () => true
    });

    state.viewportHeight = 150;
    state.rowHeight = 50;
    state.headingHeight = 30;
    state.scrollTop = 50;

    // Seed previous collection before replacing with a shifted collection containing shared anchor "a".
    state.syncCollectionScroll(currentList, 1);
    currentList = _listView("col-2", "", replacementItems, 21, true, 0);
    currentSnapshot = _snapshot({ revision: 2, list: currentList });
    state.syncCollectionScroll(currentList, 1);

    // Anchor "a" shifted down by 1 row (+50px), so logical scroll shifts from 50 to 100.
    expect(state.scrollTop).toBe(100);
    expect(state.logicalTop).toBe(100);

    // Keyboard stepping past loaded items records a pending target and requests the missing range.
    state.moveSelection(1);
    expect(state.selected?.id).toBe("a");
    state.moveSelection(1);
    state.moveSelection(1);
    state.moveSelection(1);
    expect(state.hasPendingKeyboard).toBe(true);

    // Scrolling near the unloaded tail requests listRangeChanged cleanly.
    currentList = _listView("col-2", "", replacementItems, 21, true, 0);
    currentSnapshot = _snapshot({ revision: 2, list: currentList });
    state.loadVisibleRange();
    expect(onEvent).toHaveBeenCalledWith(expect.objectContaining({
        kind: "listRangeChanged",
        collection_id: "col-2"
    }));
});

function _item(id: string): ListItem
{
    return {
        id,
        title: `Item ${id}`,
        subtitle: null,
        icon: null,
        actions: []
    };
}

function _listView(
    collectionId: string,
    searchText: string,
    items: ListItem[],
    total: number,
    hasMore = false,
    offset = 0
): ListView
{
    return {
        collection_id: collectionId,
        title: "Items",
        search_placeholder: "Search",
        search_text: searchText,
        empty_title: "Empty",
        empty_description: "",
        has_more: hasMore,
        layout: "split",
        filter: null,
        detail: null,
        selection: items[0] ? { index: 0, item: items[0] } : null,
        sections: [{
            id: "default",
            title: null,
            offset,
            total,
            items
        }]
    };
}

function _snapshot(options: { list: ListView; revision: number; }): ExtensionViewSnapshot
{
    return {
        routeId: 1,
        extensionId: "com.example.ext",
        extensionName: "Example",
        extensionIconUrl: "icon.png",
        instanceId: 1,
        generation: 1,
        viewId: "list",
        revision: options.revision,
        view: {
            kind: "list",
            list: options.list
        }
    };
}
