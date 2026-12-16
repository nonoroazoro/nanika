<script lang="ts">
import ExtensionIcon from "./ExtensionIcon.svelte";
import { menuRevealMotion } from "../ui/menu-reveal-motion";

const { name, iconUrl }: { name: string; iconUrl: string; } = $props();
const reveal = menuRevealMotion({
    initialTransform: "translateX(-8px)",
    enterToken: "--motion-identity-enter",
    openLead: 0.08,
    closeEnd: 0.78
});
</script>

<div class="extension-menu-identity" role="group" aria-label={name}>
    <span class="icon"><ExtensionIcon src={iconUrl} /></span>
    <span class="name" {@attach reveal}>{name}</span>
</div>

<style>
.extension-menu-identity { display: flex; align-items: center; flex: none; width: 100%; height: var(--menu-footer-height); overflow: hidden; padding-inline-start: calc(var(--menu-anchor-inset) - 1px); padding-inline-end: var(--space-3); background: transparent; color: var(--text-secondary); cursor: pointer; transition: color var(--motion-control) var(--motion-ease), background-color var(--motion-control) var(--motion-ease); -webkit-user-select: none; user-select: none; }
@media (hover: hover) and (pointer: fine) {
  .extension-menu-identity:hover { color: var(--text-primary); }
}
.extension-menu-identity:active { background: var(--surface-hovered); }
.icon { --icon-size: 20px; display: flex; justify-content: center; width: var(--menu-anchor-width); flex: none; }
.name { --motion-identity-enter: 220ms; min-width: 0; margin-inline-start: var(--space-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--font-meta); transform: translateX(0); opacity: 1; }
:global(.context-menu[data-state="closed"]) .name { transform: translateX(-6px); opacity: 0; }
:global(:root[data-ui-active="false"]) .extension-menu-identity { transition: none; }
@media (prefers-reduced-motion: reduce) {
  .extension-menu-identity { transition: none; }
  .name, :global(.context-menu[data-state="closed"]) .name { transform: none; }
}
</style>
