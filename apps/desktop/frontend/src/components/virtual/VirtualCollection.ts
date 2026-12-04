/**
 * Ordered records with explicit edits, so viewport updates never need a full-array diff.
 */
export class VirtualCollection<Item>
{
    private _items: Item[] = [];
    private _resetting = false;
    private readonly _listeners = new Set<
        (index: number, removed: number, items: readonly Item[], reset: boolean) => void
    >();

    get length(): number
    {
        return this._items.length;
    }

    at(index: number): Item | undefined
    {
        return this._items[index];
    }

    slice(start: number, end: number): Item[]
    {
        return this._items.slice(start, end);
    }

    reset(items: readonly Item[]): void
    {
        const removed = this.length;
        this._items = [...items];
        if (this._resetting)
        {
            return;
        }
        for (const listener of this._listeners)
        {
            listener(0, removed, this._items, true);
        }
    }

    splice(index: number, removed: number, ...items: Item[]): void
    {
        this._items.splice(index, removed, ...items);
        if (this._resetting)
        {
            return;
        }
        for (const listener of this._listeners)
        {
            listener(index, removed, items, false);
        }
    }

    /**

     * Publish one reset after a complete source replacement, never its intermediate rows.

     */
    replace(build: () => void): void
    {
        this._resetting = true;
        try
        {
            build();
        }
        finally
        {
            this._resetting = false;
            for (const listener of this._listeners)
            {
                listener(0, 0, this._items, true);
            }
        }
    }

    subscribe(listener: (index: number, removed: number, items: readonly Item[], reset: boolean) => void): () => void
    {
        this._listeners.add(listener);
        listener(0, 0, this._items, true);
        return () =>
        {
            this._listeners.delete(listener);
        };
    }
}
