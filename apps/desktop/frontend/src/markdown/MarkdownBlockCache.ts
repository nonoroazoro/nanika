import type { RootContent } from "hast";

/**

 * Worker-owned exact block comparison, including references resolved by the full parser.

 */
export class MarkdownBlockCache
{
    private readonly _owners = new Map<number, string[]>();

    update(owner: number, nodes: RootContent[]): Array<RootContent | null>
    {
        const previous = this._owners.get(owner) ?? [];
        const signatures = nodes.map(node => JSON.stringify(node));
        this._owners.set(owner, signatures);
        return nodes.map((node, index) => (signatures[index] === previous[index] ? null : node));
    }

    release(owner: number): void
    {
        this._owners.delete(owner);
    }
}
