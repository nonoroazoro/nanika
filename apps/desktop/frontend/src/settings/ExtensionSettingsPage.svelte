<script lang="ts">
import ExtensionIcon from "../components/extensions/ExtensionIcon.svelte";
import Switch from "../components/ui/Switch.svelte";
import { lifecycleErrorText } from "../localization/lifecycle-errors";
import { operationErrorText } from "../localization/operation-errors";
import { localization } from "../localization/state.svelte";
import { settingsAnchor } from "./anchor";
import DirectoryList from "./DirectoryList.svelte";
import ExtensionStatus from "./ExtensionStatus.svelte";
import { propertyGroups } from "./properties";
import SettingsActions from "./SettingsActions.svelte";
import SettingsField from "./SettingsField.svelte";
import SettingsValue from "./SettingsValue.svelte";

import type { ExtensionResourceScope } from "../generated/ExtensionResourceScope";
import type { ExtensionSettings } from "../generated/ExtensionSettings";
import type { LocalizedText } from "../generated/LocalizedText";
import type { ExtensionPresentation } from "../localization/ExtensionPresentation";
import type { ExtensionSettingsState } from "./ExtensionSettingsState.svelte";
import type { SettingsError } from "./SettingsError";

const {
    extension,
    state,
    presentation,
    toggling,
    togglingStartedAt,
    groups,
    text,
    onToggleEnabled,
    onPickDirectory,
    onInvokeAction,
    onNotify
}: {
    extension: ExtensionSettings;
    state: ExtensionSettingsState | undefined;
    presentation: ExtensionPresentation;
    toggling: boolean;
    togglingStartedAt: number | undefined;
    groups: ReturnType<typeof propertyGroups>;
    text: (value: LocalizedText, scope?: ExtensionResourceScope) => string;
    onToggleEnabled: (id: string, enabled: boolean) => Promise<void>;
    onPickDirectory: (extensionId: string, key: string) => Promise<string | null>;
    onInvokeAction: (actionId: string, confirmed: boolean) => Promise<void>;
    onNotify: (error: SettingsError) => void;
} = $props();

const values = $derived(state?.values ?? {});
</script>

<div class="extension-page" id={settingsAnchor(extension.id, { kind: "page" })}>
    <header>
        <div class="extension-heading">
            <span class="heading-icon"><ExtensionIcon src={extension.iconUrl} /></span><div>
                <h1>{text(extension.name, extension.resourceScope)}</h1>
                {#key extension.id}<ExtensionStatus lifecycleState={extension.state} />{/key}
            </div>
        </div>
    </header>
    {#if extension.lifecycleError}
        <p class="lifecycle-error" role="alert">
            {lifecycleErrorText(extension.lifecycleError, localization.locale, value => localization.text(value))}
        </p>
    {/if}
    {#key extension.id}
        <form
            onsubmit={event =>
            {
                event.preventDefault();
                state?.commitEdits();
            }}
        >
            <div class="fields">
                <section
                    class="property scalar settings-search-target"
                    id={settingsAnchor(extension.id, { kind: "enabled" })}
                    aria-labelledby="extension-enabled-title"
                >
                    <div class="property-copy">
                        <h2 id="extension-enabled-title">
                            {localization.text({ message: "settings-enable-extension-title" })}
                        </h2>
                    </div>
                    <div class="property-control">
                        <SettingsField
                            busy={extension.pending || toggling}
                            label={localization.text({
                                message: "settings-enable-extension",
                                args: { name: text(extension.name, extension.resourceScope) }
                            })}
                            startedAt={togglingStartedAt}
                        >
                            <Switch
                                checked={extension.enabled}
                                label={localization.text({
                                    message: "settings-enable-extension",
                                    args: { name: text(extension.name, extension.resourceScope) }
                                })}
                                onChange={enabled =>
                                {
                                    void onToggleEnabled(extension.id, enabled);
                                }}
                            />
                        </SettingsField>
                    </div>
                </section>
            </div>
            {#if !extension.configurationError && groups.length > 0}
                {#each groups as [group, properties] (group.id)}
                    <section
                        class="configuration-group"
                        aria-label={text(group.title, extension.resourceScope)}
                    >
                        <h2>{text(group.title, extension.resourceScope)}</h2>
                        <div class="fields">
                            {#each properties as [key, property] (key)}
                                <section
                                    class="property settings-search-target"
                                    id={settingsAnchor(extension.id, { kind: "field", key })}
                                    class:directory={property.type === "array" && property.items?.format === "directory"}
                                    class:scalar={property.type === "boolean" || property.type === "integer" || property.type === "integerLimit"}
                                    aria-labelledby={`title-${key}`}
                                >
                                    {#if !(property.type === "array" && property.items?.format === "directory")}<div class="property-copy">
                                            <h3 id={`title-${key}`}>
                                                {text(property.title, extension.resourceScope)}
                                            </h3>
                                            {#if property.description}<p>
                                                    {text(property.description, extension.resourceScope)}
                                                </p>{/if}
                                        </div>{/if}
                                    <div class="property-control">
                                        <SettingsField
                                            busy={state?.phase.get(key) !== undefined}
                                            label={text(property.title, extension.resourceScope)}
                                            startedAt={state?.startedAt.get(key)}
                                            progress={state?.progress.get(key)}
                                            onCommit={() => state?.commit(key)}
                                        >
                                            {#if property.type === "array" && property.items?.format === "directory"}
                                                <DirectoryList
                                                    paths={values[key] as string[]}
                                                    maximum={property.maxItems ?? 0}
                                                    label={text(property.title, extension.resourceScope)}
                                                    titleId={`title-${key}`}
                                                    description={property.description ? text(property.description, extension.resourceScope) : null}
                                                    onPick={() => onPickDirectory(extension.id, key)}
                                                    onChange={paths =>
                                                    {
                                                        void state?.change(key, paths);
                                                    }}
                                                />
                                            {:else}
                                                <SettingsValue
                                                    schema={property}
                                                    value={values[key]}
                                                    label={text(property.title, extension.resourceScope)}
                                                    id={`setting-${key}`}
                                                    onChange={value => state?.edit(key, value)}
                                                    onCommit={() => state?.commit(key)}
                                                />
                                            {/if}
                                        </SettingsField>
                                    </div>
                                </section>
                            {/each}
                        </div>
                    </section>
                {/each}
            {/if}
            {#if extension.configuration?.contribution.actions.length}
                {#key extension.instanceId}
                    <SettingsActions
                        extensionId={extension.id}
                        iconUrl={extension.iconUrl}
                        actions={extension.configuration.contribution.actions}
                        {presentation}
                        disabled={!extension.enabled || extension.pending || extension.instanceId === null}
                        onInvoke={onInvokeAction}
                        onError={onNotify}
                    />
                {/key}
            {/if}
            {#if extension.configurationError}
                <p class="lifecycle-error" role="alert">
                    {
                        operationErrorText(extension.configurationError, localization.locale, value => localization.text(value))
                    }
                </p>
            {/if}
        </form>
    {/key}
</div>

<style>
.lifecycle-error {
    max-height: 35vh;
    overflow: auto;
    overflow-anchor: none;
    overflow-wrap: anywhere;
    overscroll-behavior: contain;
    white-space: pre-wrap;
}

.configuration-group > h2 { margin: 0 0 var(--space-2); font-size: var(--settings-description-size); line-height: var(--settings-description-line-height); color: var(--text-secondary); font-weight: var(--settings-heading-weight); }
.extension-heading { display: flex; align-items: center; gap: 12px; }
.heading-icon { --icon-size: 48px; display: block; flex-shrink: 0; }
.extension-page { max-width: 52rem; margin: 0 auto; padding: var(--space-4) var(--space-6) var(--space-6); }
.extension-page { display: flex; flex-direction: column; min-height: 100%; overflow-wrap: anywhere; }
header { margin-bottom: var(--settings-group-gap); }
h1 { margin: 0; font-size: 20px; line-height: 26px; font-weight: var(--settings-heading-weight); }
p { color: var(--text-secondary); font-size: var(--settings-description-size); line-height: var(--settings-description-line-height); }
form { display: flex; flex: 1; min-height: 0; flex-direction: column; }
@media (width < 800px) { .extension-page { padding: var(--space-4) var(--space-4) var(--space-6); } }
</style>
