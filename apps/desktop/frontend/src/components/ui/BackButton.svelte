<script lang="ts">
import Button from "./Button.svelte";
import ChevronLeftIcon from "../icons/ChevronLeftIcon.svelte";
import { localization } from "../../localization/state.svelte";
const { onclick }: { onclick: () => void; } = $props();
</script>

<Button class="back" {onclick} aria-label={localization.text({ message: "view-back" })}>
    <ChevronLeftIcon size={16} />
</Button>

<style>
:global(button.back) { display: inline-grid; place-items: center; justify-self: center; flex-shrink: 0; width: 2rem; height: 2rem; min-height: 0; padding: 0; border: 0; border-radius: var(--control-radius); color: var(--text-secondary); }
:global(button.back svg) { display: block; }
</style>
