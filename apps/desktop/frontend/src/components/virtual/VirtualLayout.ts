/**
 * Dual Fenwick height index for stable keyed rows:
 * - Measured pixel heights drive viewport layout and scroll anchoring.
 * - Immutable estimated weights drive scrollbar thumb geometry so loading
 *   unmeasured rows never shifts or resizes the scrollbar thumb.
 */
export class VirtualLayout
{
    private _keys: string[] = [];
    private _positions = new Map<string, number>();
    private _heights = new Map<string, number>();
    private _metricWeights = new Map<string, number>();
    private _values: number[] = [];
    private _tree: number[] = [];
    private _metricValues: number[] = [];
    private _metricTree: number[] = [];

    get length(): number
    {
        return this._keys.length;
    }

    get total(): number
    {
        return this.offset(this.length);
    }

    get metricTotal(): number
    {
        return this.metricOffset(this.length);
    }

    get allMeasured(): boolean
    {
        return this._heights.size === this._keys.length;
    }

    reset(rows: Array<{ height: number; key: string; }>): void
    {
        this._keys = rows.map(row => row.key);
        this._positions = new Map(rows.map((row, index) => [row.key, index]));
        this._values = rows.map(row => this._heights.get(row.key) ?? row.height);
        this._metricValues = rows.map(row =>
        {
            const weight = this._metricWeights.get(row.key) ?? Math.max(1, row.height);
            this._metricWeights.set(row.key, weight);
            return weight;
        });
        this._tree = _buildTree(this._values);
        this._metricTree = _buildTree(this._metricValues);
        for (const key of this._heights.keys())
        {
            if (!this._positions.has(key))
            {
                this._heights.delete(key);
            }
        }
        for (const key of this._metricWeights.keys())
        {
            if (!this._positions.has(key))
            {
                this._metricWeights.delete(key);
            }
        }
    }

    splice(index: number, removed: number, rows: Array<{ height: number; key: string; }>): void
    {
        if (index === this.length && removed === 0)
        {
            for (const row of rows)
            {
                const height = this._heights.get(row.key) ?? row.height;
                const weight = this._metricWeights.get(row.key) ?? Math.max(1, row.height);
                const position = this.length;
                this._positions.set(row.key, position);
                this._metricWeights.set(row.key, weight);
                this._keys.push(row.key);
                this._values.push(height);
                this._metricValues.push(weight);
                const cursor = position + 1;
                const left = cursor - (cursor & -cursor);
                this._tree[cursor] = height + this.offset(position) - this.offset(left);
                this._metricTree[cursor] = weight + this.metricOffset(position) - this.metricOffset(left);
            }
            return;
        }
        if (removed === rows.length && rows.every((row, offset) => this._keys[index + offset] === row.key))
        {
            return;
        }
        const next = this._keys.map((key, position) => ({ key, height: this._values[position] ?? 0 }));
        next.splice(index, removed, ...rows);
        this.reset(next);
    }

    measure(key: string, height: number, finalize = true): number
    {
        const index = this._positions.get(key);
        if (index === undefined || !Number.isFinite(height) || height <= 0)
        {
            return 0;
        }
        const delta = height - (this._values[index] ?? 0);
        this._values[index] = height;
        if (finalize)
        {
            this._heights.set(key, height);
        }
        this._add(index, delta);
        return delta;
    }

    isMeasured(key: string): boolean
    {
        return this._heights.has(key);
    }

    height(key: string): number
    {
        return this._values[this.index(key)] ?? 0;
    }

    index(key: string): number
    {
        return this._positions.get(key) ?? -1;
    }

    offset(index: number): number
    {
        return _prefixSum(this._tree, Math.min(index, this.length));
    }

    metricOffset(index: number): number
    {
        return _prefixSum(this._metricTree, Math.min(index, this.length));
    }

    at(offset: number): number
    {
        return _indexAt(this._tree, this.length, offset);
    }

    /**
     * Map a measured pixel offset into immutable metric space.
     * @param pixelOffset Offset in pixels from the top of the virtual list
     */
    metricAtOffset(pixelOffset: number): number
    {
        if (this.length === 0 || pixelOffset <= 0)
        {
            return 0;
        }
        if (pixelOffset >= this.total)
        {
            return this.metricTotal;
        }
        const index = this.at(pixelOffset);
        const start = this.offset(index);
        const measured = Math.max(1, this._values[index] ?? 1);
        const fraction = Math.max(0, Math.min(1, (pixelOffset - start) / measured));
        return this.metricOffset(index) + (fraction * (this._metricValues[index] ?? 0));
    }

    /**
     * Map an immutable metric position back into measured pixel space.
     * @param metricPosition Position in [0, metricTotal]
     */
    offsetAtMetric(metricPosition: number): number
    {
        if (this.length === 0 || metricPosition <= 0)
        {
            return 0;
        }
        if (metricPosition >= this.metricTotal)
        {
            return this.total;
        }
        const index = _indexAt(this._metricTree, this.length, metricPosition);
        const start = this.metricOffset(index);
        const weight = Math.max(1, this._metricValues[index] ?? 1);
        const fraction = Math.max(0, Math.min(1, (metricPosition - start) / weight));
        return this.offset(index) + (fraction * (this._values[index] ?? 0));
    }

    private _add(index: number, delta: number): void
    {
        for (let cursor = index + 1; cursor < this._tree.length; cursor += cursor & -cursor)
        {
            this._tree[cursor] = (this._tree[cursor] ?? 0) + delta;
        }
    }
}

function _buildTree(values: number[]): number[]
{
    const tree = new Array<number>(values.length + 1).fill(0);
    // Linear Fenwick construction keeps a streaming metadata refresh O(n).
    values.forEach((value, index) =>
    {
        const cursor = index + 1;
        tree[cursor] = (tree[cursor] ?? 0) + value;
        const parent = cursor + (cursor & -cursor);
        if (parent < tree.length)
        {
            tree[parent] = (tree[parent] ?? 0) + (tree[cursor] ?? 0);
        }
    });
    return tree;
}

function _prefixSum(tree: number[], count: number): number
{
    let sum = 0;
    for (let cursor = count; cursor > 0; cursor -= cursor & -cursor)
    {
        sum += tree[cursor] ?? 0;
    }
    return sum;
}

function _indexAt(tree: number[], length: number, offset: number): number
{
    let index = 0;
    let sum = 0;
    for (let step = 2 ** Math.floor(Math.log2(Math.max(1, length))); step; step = Math.floor(step / 2))
    {
        const next = index + step;
        if (next <= length && sum + (tree[next] ?? 0) <= offset)
        {
            index = next;
            sum += tree[next] ?? 0;
        }
    }
    return Math.min(index, Math.max(0, length - 1));
}
