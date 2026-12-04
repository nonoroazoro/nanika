<script lang="ts">
import { fade } from "svelte/transition";
import { motionAvailability } from "../motion/policy";
import { uiActivity } from "../../ui/activity";

const motion = motionAvailability();
// A local outro fades completed scans without retaining an outgoing route in document flow.
const { label, delay = 180 }: { label: string | null; delay?: number; } = $props();
let revealed = $state(false);

$effect(() =>
{
    if (label === null || !$uiActivity.visible)
    {
        revealed = false;
    }
});
</script>

{#if label !== null && $uiActivity.visible}
    <div
        class="scan-progress"
        out:fade={{ duration: $motion && revealed ? 90 : 0 }}
        onanimationstart={() =>
        {
            revealed = true;
        }}
        style={`--scan-delay: ${delay}ms`}
        role="status"
        aria-label={label}
        data-ui-active={$uiActivity.focused}
    >
        <span class="scan-beam" aria-hidden="true"></span>
    </div>
{/if}

<style>
.scan-progress { position: absolute; inset: auto 0 0; height: 2px; overflow: hidden; pointer-events: none; opacity: 0; animation: scan-reveal var(--motion-enter) var(--motion-ease) var(--scan-delay) forwards; }
.scan-beam { display: block; width: 20%; height: 100%; background: linear-gradient(90deg, transparent, var(--accent), transparent); animation: scan-travel 1.2s ease-in-out infinite alternate; }
.scan-progress[data-ui-active="false"], .scan-progress[data-ui-active="false"] .scan-beam { animation-play-state: paused; }
@keyframes scan-reveal { to { opacity: 1; } }
@keyframes scan-travel { from { transform: translateX(-100%); } to { transform: translateX(500%); } }
@media (prefers-reduced-motion: reduce) { .scan-progress { animation: scan-reveal 0s linear var(--scan-delay) forwards; } .scan-beam { animation: none; width: 100%; opacity: .45; } }
</style>
