<script lang="ts">
import { MorphIcon as MorphingIcon } from "morphicons/svelte";
import { motionAvailability } from "../motion/policy";

import type { MorphHandle } from "morphicons/svelte";
import type { IconInput } from "morphicons";
import type { IconProps } from "../../types/IconProps";

const { icon, size = 24, strokeWidth = 2, class: className = "" }: IconProps & { icon: IconInput; } = $props();
const available = motionAvailability();
let handle = $state<MorphHandle>();

$effect(() =>
{
    // The library applies reduced motion to the next morph; settle an active one
    // immediately when Nanika hides, loses focus, or the user reduces motion.
    if (!$available)
    {
        handle?.set(icon);
    }
});
</script>

<MorphingIcon
    bind:this={handle}
    {icon}
    {size}
    {strokeWidth}
    class={className}
    spring="smooth"
    reducedMotion={$available ? "never" : "always"}
    focusable="false"
    style="display: block"
/>
