<script lang="ts">
import { onMount, tick } from "svelte";
import appIcon from "../../shell/icons/icon.png";
import { onboarding } from "./bridge/onboarding";
import MorphIcon from "./components/icons/MorphIcon.svelte";
import { clearShortcut, undo } from "./components/icons/paths";
import Button from "./components/ui/Button.svelte";
import { localization } from "./localization/state.svelte";
import { settingsErrorText } from "./settings/error-presentation";
import { hostSettingsFailure } from "./settings/host-settings-errors";
import ShortcutRecorder from "./settings/ShortcutRecorder.svelte";

import type { OnboardingSnapshot } from "./generated/OnboardingSnapshot";
import type { HostSettingsFailure } from "./generated/HostSettingsFailure";

const { bridge = onboarding }: { bridge?: typeof onboarding; } = $props();

let snapshot = $state.raw<OnboardingSnapshot | null>(null);
let selection = $state("");
let cleared = $state(false);
let recording = $state(false);
const shortcut = $derived(cleared ? null : selection);
let error = $state.raw<HostSettingsFailure | null>(null);
let busy = $state(false);

onMount(() =>
{
    void _load();
});

async function _load(): Promise<void>
{
    try
    {
        snapshot = await bridge.read();
        localization.initialize(1, snapshot.localization, snapshot.platform);
        document.documentElement.lang = localization.locale;
        selection = snapshot.shortcut;
        await tick();
        await bridge.show(true);
    }
    catch (cause)
    {
        console.error("Could not present shortcut setup", cause);
    }
}

function _toggleShortcut(): void
{
    cleared = !cleared;
    error = null;
}

function _select(value: string): void
{
    selection = value;
    cleared = false;
    error = null;
}

async function _start(): Promise<void>
{
    if (busy)
    {
        return;
    }
    busy = true;
    error = null;
    try
    {
        await bridge.save(shortcut);
        await bridge.show(false);
    }
    catch (cause)
    {
        error = hostSettingsFailure(cause);
    }
    finally
    {
        busy = false;
    }
}

function _closeOnEscape(event: KeyboardEvent): void
{
    if (event.key !== "Escape" || event.defaultPrevented || event.isComposing || event.repeat || busy || recording)
    {
        return;
    }
    void bridge.show(false).catch(cause => console.error("Could not close onboarding", cause));
}
</script>

<svelte:window onkeydown={_closeOnEscape} />

{#if snapshot}
    <main class="setup" aria-labelledby="shortcut-heading">
        <img src={appIcon} width="72" height="72" alt="" draggable="false" />
        <h1 id="shortcut-heading">{localization.text({ message: "settings-shortcut-setup" })}</h1>
        <fieldset disabled={busy}>
            <ShortcutRecorder bind:recording value={shortcut} describedBy="shortcut-guidance" onChange={_select} />
            <Button
                pressFeedback={false}
                class={["shortcut-toggle", { clear: !cleared }]}
                aria-label={localization.text({ message: cleared ? "settings-shortcut-restore" : "settings-shortcut-clear" })}
                onclick={_toggleShortcut}
            >
                <MorphIcon icon={cleared ? undo : clearShortcut} size={18} strokeWidth={2} spring="snappy" />
            </Button>
        </fieldset>
        <div id="shortcut-guidance" aria-live="polite">
            {#if recording}
                <p>{localization.text({ message: "settings-shortcut-recording-hint" })}</p>
            {:else if error}
                <p class="error">{settingsErrorText(error, localization.locale, value => localization.text(value))}</p>
                {#if error.primary.kind === "host" && error.primary.code === "shortcutRegistrationFailed"}
                    <p>{localization.text({ message: "settings-shortcut-conflict" })}</p>
                {/if}
            {:else if shortcut === null}
                <p>{localization.text({ message: "settings-shortcut-tray" })}</p>
            {:else if shortcut !== snapshot.shortcut}
                <p>{localization.text({ message: "settings-shortcut-selected" })}</p>
            {:else}
                <p>{localization.text({ message: "settings-shortcut-instructions" })}</p>
            {/if}
        </div>
        <footer>
            <Button
                variant="primary"
                pressFeedback={false}
                size="action"
                disabled={busy}
                aria-busy={busy}
                onclick={_start}
            >
                {localization.text({ message: "settings-shortcut-start" })}
            </Button>
        </footer>
    </main>
{/if}

<style>
.setup {
    display: grid;
    box-sizing: border-box;
    height: 100%;
    grid-template-rows: 72px 32px 48px minmax(0, 1fr) 38px;
    justify-items: center;
    gap: 16px;
    padding: 36px 0 32px;
    background: var(--surface-window);
    color: var(--text-primary);
    text-align: center;
}
h1 { margin: 0; font-size: 22px; line-height: 32px; font-weight: 600; letter-spacing: -0.02em; }
fieldset { position: relative; margin: 0; border: 0; padding: 0; min-width: 0; }
fieldset :global(.ui-button.shortcut-toggle) { position: absolute; inset-inline-start: calc(100% + 6px); top: 8px; width: 32px; height: 32px; padding: 0; border-radius: var(--control-radius); --shortcut-color: var(--text-success); color: var(--shortcut-color); }
fieldset :global(.ui-button.shortcut-toggle:is(:hover, :focus-visible, :active)) { background: transparent; }
fieldset :global(.ui-button.shortcut-toggle:focus-visible) { outline: 1px solid var(--accent); outline-offset: -3px; }
fieldset :global(.ui-button.shortcut-toggle.clear) { --shortcut-color: var(--text-danger); }
@media (hover: hover) {
    fieldset :global(.ui-button.shortcut-toggle:hover:not(:disabled)) { color: color-mix(in srgb, var(--shortcut-color) 72%, var(--text-primary)); }
    fieldset :global(.shortcut-toggle:hover:not(:disabled) svg) { stroke-width: 2.6; }
}
@media (prefers-reduced-motion: no-preference) {
    :global(:root[data-ui-active="true"]) fieldset :global(.shortcut-toggle svg) { transition: stroke-width var(--motion-control) var(--motion-ease); }
}
fieldset :global(.recording-prompt) { font-size: 16px; line-height: 26px; font-weight: 500; }
fieldset :global(.recorder kbd) { font-size: 15px; height: 26px; padding: 0 8px; }
fieldset :global(.recorder button), footer :global(.ui-button) { width: 208px; border-radius: var(--radius-row); }
fieldset :global(.recorder button) { height: 48px; }
#shortcut-guidance { width: min(378px, 100%); overflow-wrap: anywhere; text-wrap: balance; overflow: auto; color: var(--text-secondary); font-size: 14px; line-height: 20px; }
p { margin: 0; }
.error { color: var(--text-danger); }
footer :global(.ui-button) { position: relative; height: 38px; font-size: 15px; }
footer :global(.ui-button)::before {
    content: "";
    position: absolute;
    inset: -1px;
    border-radius: inherit;
    pointer-events: none;
    background: linear-gradient(to bottom, rgb(255 255 255 / 12%), transparent 75%);
    box-shadow: 0 4px 12px -3px color-mix(in srgb, var(--accent) 42%, transparent);
    opacity: 0;
}
@media (hover: hover) and (pointer: fine) {
    :global(:root[data-ui-active="true"]) footer :global(.ui-button:hover:not(:active, :disabled))::before { opacity: 1; }
}
@media (prefers-reduced-motion: no-preference) {
    :global(:root[data-ui-active="true"]) footer :global(.ui-button)::before { transition: opacity var(--motion-switch) var(--motion-ease); }
}
</style>
