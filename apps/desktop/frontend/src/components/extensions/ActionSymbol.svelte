<script module lang="ts">
import type { IconNode } from "morphicons";
import type { ActionIcon } from "../../generated/ActionIcon";
import type { TargetPlatform } from "../../generated/TargetPlatform";
import MorphIcon from "../icons/MorphIcon.svelte";
import {
    arrowUp,
    folderOpen,
    history,
    lockKeyhole,
    logOut,
    monitorOff,
    moon,
    pencil,
    plus,
    power,
    rotateCw,
    square,
    trash
} from "../icons/paths";

// Protocol values select trusted host geometry, never extension-supplied SVG.
const symbols: Record<ActionIcon, IconNode> = {
    "arrow-up": arrowUp,
    square,
    plus,
    history,
    pencil,
    "folder-open": folderOpen,
    "lock-keyhole": lockKeyhole,
    "log-out": logOut,
    "monitor-off": monitorOff,
    moon,
    power,
    "rotate-cw": rotateCw,
    trash
};

// Shared code points in Segoe Fluent Icons (Windows 11) and Segoe MDL2 Assets (Windows 10).
// https://learn.microsoft.com/windows/apps/design/iconography/segoe-fluent-icons-font
const windowsSymbols: Partial<Record<ActionIcon, string>> = {
    "folder-open": "\uED25",
    "lock-keyhole": "\uE72E",
    "log-out": "\uF3B1",
    "monitor-off": "\uE7F4",
    "moon": "\uE708",
    "power": "\uE7E8",
    "rotate-cw": "\uE777",
    "trash": "\uE74D"
};
</script>

<script lang="ts">
const { name, platform, plain = false }: { name: ActionIcon; platform?: TargetPlatform | null; plain?: boolean; } =
    $props();
</script>

{#if platform === "windows" && windowsSymbols[name] && !plain}
    <span class="windows-icon" aria-hidden="true">{windowsSymbols[name]}</span>
{:else}
    <span class="action-icon" class:plain aria-hidden="true">
        <MorphIcon icon={symbols[name]} size="var(--action-symbol-size, 1.125rem)" strokeWidth={1.8} />
    </span>
{/if}

<style>
.windows-icon {
  display: grid;
  width: var(--icon-size);
  height: var(--icon-size);
  place-items: center;
  color: var(--text-primary);
  filter: saturate(var(--icon-saturation));
  font-family: "Segoe Fluent Icons", "Segoe MDL2 Assets";
  font-size: 20px;
  font-weight: 400;
  line-height: 1;
}

.action-icon {
  display: grid;
  /* Native app assets include transparent margins inside the shared icon column. */
  width: calc(var(--icon-size) - 2px);
  height: calc(var(--icon-size) - 2px);
  place-items: center;
  border-radius: 25%;
  background: linear-gradient(to bottom, #a8a8ae, #828287 50%, #5b5b60);
  color: #fff;
  filter: saturate(var(--icon-saturation));
  box-shadow: inset 0 0.5px 0 rgb(255 255 255 / 12%), 0 0.5px 1px rgb(0 0 0 / 12%);
}
.action-icon.plain { width: 1rem; height: 1rem; border-radius: 0; background: none; color: inherit; box-shadow: none; --action-symbol-size: 1rem; }
</style>
