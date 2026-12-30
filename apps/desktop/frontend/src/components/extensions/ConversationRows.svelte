<script lang="ts">
import { untrack } from "svelte";
import { cubicOut } from "svelte/easing";
import { motionAvailability } from "../motion/policy";
import { duration } from "../motion/tokens";
import type { Snippet } from "svelte";
import type { ConversationRow } from "./ConversationRow";
import VirtualList from "../virtual/VirtualList.svelte";
import { VirtualCollection } from "../virtual/VirtualCollection";
const {
    rows,
    collection,
    viewport,
    following,
    smoothFollow = false,
    compact = false,
    children: renderRow,
    onRange,
    motionTurn
}: {
    rows?: ConversationRow[];
    collection?: VirtualCollection<ConversationRow>;
    viewport: HTMLElement | null;
    following: boolean;
    smoothFollow?: boolean;
    compact?: boolean;
    motionTurn?: string;
    children: Snippet<[ConversationRow]>;
    onRange: (rows: ConversationRow[]) => void;
} = $props();
const motion = motionAvailability();
const local = new VirtualCollection<ConversationRow>();
const source = $derived(collection ?? local);
let list = $state<VirtualList<ConversationRow>>();
$effect(() =>
{
    const current = rows;
    if (!collection && current)
    {
        untrack(() => local.reset(current));
    }
});
function _estimate(row: ConversationRow): number
{
    if (row.kind === "activity")
    {
        return 36;
    }
    const lines = Math.max(row.message.document.lineCount, Math.ceil(row.message.document.utf16Length / 48));
    return Math.max(80, Math.min(100_000, (lines * 24) + 64));
}
export function destination(key: string): number | null
{
    return list?.destination(key) ?? null;
}
export function scrollToOffset(top: number): void
{
    list?.scrollToOffset(top);
}
export function questionAt(inset = 32): string | null
{
    for (let index = list?.indexAtTop(inset) ?? 0; index >= 0; index--)
    {
        const row = source.at(index);
        if (row?.kind === "message" && row.message.role === "user")
        {
            return row.message.id;
        }
    }
    return null;
}
</script>
<VirtualList
    bind:this={list}
    collection={source}
    itemKey={row => row.key}
    estimate={_estimate}
    {viewport}
    following={following && !compact}
    smoothFollow={smoothFollow && !compact}
    anchorMeasurements={!compact || !following}
    ownsScrollMetric={!compact}
    virtualizeAbove={compact ? 0 : 60}
    {onRange}
    rowMotion={(element, row) =>
    {
        const live = row.kind === "activity" ? row.turn.id === motionTurn : row.turnId === motionTurn;
        return {
            duration: $motion && !compact && live ? duration(element, "--motion-selection") : 0,
            easing: cubicOut,
            // Fractional tracks follow late text/image geometry instead of freezing an estimated pixel height.
            css: progress => `grid-template-rows:${progress}fr;opacity:${progress};min-height:0;overflow:clip;`
        };
    }}
>
    {#snippet children(row: ConversationRow, index: number)}
        {const previous = $derived(source.at(index - 1))}
        <div
            class={["conversation-row-content", {
                compact,
                activity: row.kind === "activity",
                last: index === source.length - 1,
                "after-answer": !compact && row.kind === "message" && row.message.role === "user" && previous?.kind === "message"
                    && previous.message.role === "assistant"
            }]}
        >
            {@render renderRow(row)}
        </div>
    {/snippet}
</VirtualList>
<style>
.conversation-row-content { display: flex; flex-direction: column; min-width: 0; padding-block-end: 1rem; }
.conversation-row-content.activity { padding-block-end: .25rem; }
.conversation-row-content.compact { padding-block-end: .375rem; }
.conversation-row-content.after-answer { padding-block-start: .75rem; }
.conversation-row-content.last { padding-block-end: 0; }
</style>
