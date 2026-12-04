<script lang="ts">
import type { ViewItemIcon } from "../../generated/ViewItemIcon";
import fileIcon from "../../assets/clipboard-file.png";
import imageIcon from "../../assets/clipboard-image.png";
import textIcon from "../../assets/clipboard-text.png";

import MessageCircleIcon from "../icons/MessageCircleIcon.svelte";
import TerminalIcon from "../icons/TerminalIcon.svelte";
import ChevronLeftIcon from "../icons/ChevronLeftIcon.svelte";
import ArrowRightIcon from "../icons/ArrowRightIcon.svelte";

const { kind }: { kind: Extract<ViewItemIcon, string>; } = $props();
const icons: Record<"files" | "image" | "text", string> = { files: fileIcon, image: imageIcon, text: textIcon };
</script>

{#if kind === "text" || kind === "files" || kind === "image"}
    <img src={icons[kind]} alt="" aria-hidden="true" />
{:else}
    <span class="semantic-icon" class:chat={kind === "chat"} aria-hidden="true">
        {#if kind === "chat"}<MessageCircleIcon size={19} strokeWidth={1.7} />
        {:else if kind === "terminal"}<TerminalIcon size={19} strokeWidth={1.7} />
        {:else if kind === "back"}<ChevronLeftIcon size={19} strokeWidth={1.7} />
        {:else}<ArrowRightIcon size={19} strokeWidth={1.7} />{/if}
    </span>
{/if}

<style>
img { display: block; width: var(--icon-size); height: var(--icon-size); object-fit: contain; filter: saturate(var(--icon-saturation)); }
.semantic-icon { display: grid; width: var(--icon-size); height: var(--icon-size); place-items: center; border-radius: 8px; background: var(--control-surface); color: var(--text-secondary); filter: saturate(var(--icon-saturation)); }
.semantic-icon.chat { color: var(--accent); }
</style>
