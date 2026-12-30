<script lang="ts">
import { SvelteSet } from "svelte/reactivity";
import ExtensionIcon from "../components/extensions/ExtensionIcon.svelte";
import ViewItemIcon from "../components/extensions/ViewItemIcon.svelte";
import ChevronDownIcon from "../components/icons/ChevronDownIcon.svelte";
import Switch from "../components/ui/Switch.svelte";
import { lifecycleErrorText } from "../localization/lifecycle-errors";
import { operationErrorText } from "../localization/operation-errors";
import { localization } from "../localization/state.svelte";
import { settingsAnchor } from "./anchor";
import DirectoryList from "./DirectoryList.svelte";
import { settingsErrorText } from "./error-presentation";
import ExtensionCommandsSection from "./ExtensionCommandsSection.svelte";
import ExtensionStatus from "./ExtensionStatus.svelte";
import InlinePropertyAction from "./InlinePropertyAction.svelte";
import { propertyGroups } from "./properties";
import SettingsActions from "./SettingsActions.svelte";
import SettingErrorIndicator from "./SettingErrorIndicator.svelte";
import SettingHint from "./SettingHint.svelte";
import SettingsField from "./SettingsField.svelte";
import SettingsValue from "./SettingsValue.svelte";

import type { ConfigurationProperty } from "../generated/ConfigurationProperty";
import type { ExtensionResourceScope } from "../generated/ExtensionResourceScope";
import type { ExtensionSettings } from "../generated/ExtensionSettings";
import type { LocalizedText } from "../generated/LocalizedText";
import type { OperationError } from "../generated/OperationError";
import type { SettingsAction } from "../generated/SettingsAction";
import type { TargetPlatform } from "../generated/TargetPlatform";
import type { ExtensionPresentation } from "../localization/ExtensionPresentation";
import type { ExtensionSettingsState } from "./ExtensionSettingsState.svelte";
import type { InlinePropertyActionState } from "./SettingsController.svelte";
import type { SettingsError } from "./SettingsError";

const {
    extension,
    resourceOrigin = "",
    platform = null,
    state,
    presentation,
    toggling,
    togglingStartedAt,
    groups,
    text,
    inlineActionState,
    busyCommands,
    commandErrors,
    onToggleEnabled,
    onSaveCommand,
    onPickDirectory,
    onInvokeAction,
    onInvokeInlineAction,
    onClearInlineAction,
    onNotify,
    onClearHighlight
}: {
    extension: ExtensionSettings;
    resourceOrigin?: string;
    platform?: TargetPlatform | null;
    state: ExtensionSettingsState | undefined;
    presentation: ExtensionPresentation;
    toggling: boolean;
    togglingStartedAt: number | undefined;
    groups: ReturnType<typeof propertyGroups>;
    text: (value: LocalizedText, scope?: ExtensionResourceScope) => string;
    inlineActionState?: (key: string) => InlinePropertyActionState | undefined;
    busyCommands?: ReadonlySet<string>;
    commandErrors?: ReadonlyMap<string, OperationError>;
    onToggleEnabled: (id: string, enabled: boolean) => Promise<void>;
    onSaveCommand?: (
        command: string,
        patch: { enabled?: boolean; requireConfirmation?: boolean; }
    ) => Promise<void>;
    onPickDirectory: (extensionId: string, key: string) => Promise<string | null>;
    onInvokeAction: (extensionId: string, instanceId: number, actionId: string, confirmed: boolean) => Promise<void>;
    onInvokeInlineAction?: (key: string, actionId: string) => Promise<void>;
    onClearInlineAction?: (key: string) => void;
    onNotify: (error: SettingsError) => void;
    onClearHighlight?: () => void;
} = $props();

const values = $derived(state?.values ?? {});
const savedValues = $derived(state?.saved ?? {});
const openGroups = new SvelteSet<string>();
const instantGroups = new SvelteSet<string>();
const _commandsSection: { current?: ReturnType<typeof ExtensionCommandsSection>; } = {};
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const _seenErrors = new Map<string, unknown>();
let _trackedExtensionId = "";

const propertyActions = $derived.by(() =>
{
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const mapped = new Map<string, SettingsAction>();
    for (const item of extension.configuration?.contribution.actions ?? [])
    {
        if (item.property)
        {
            mapped.set(item.property, item);
        }
    }
    return mapped;
});
const standaloneActions = $derived(
    (extension.configuration?.contribution.actions ?? []).filter(item => !item.property)
);

const titleCounts = $derived.by(() =>
{
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const counts = new Map<string, number>();
    for (const [, properties] of groups)
    {
        for (const [, property] of properties)
        {
            const title = text(property.title, extension.resourceScope);
            counts.set(title, (counts.get(title) ?? 0) + 1);
        }
    }
    return counts;
});
const advancedGroupCount = $derived(
    groups.filter(([, properties]) => properties.some(([, property]) => property.advanced)).length
);

$effect(() =>
{
    if (extension.id !== _trackedExtensionId)
    {
        _trackedExtensionId = extension.id;
        openGroups.clear();
        instantGroups.clear();
        _seenErrors.clear();
    }
    const errors = state?.errors;
    for (const [group, properties] of groups)
    {
        for (const [key, property] of properties)
        {
            if (!property.advanced)
            {
                continue;
            }
            const inlineState = inlineActionState?.(key);
            const current = errors?.get(key) ?? (inlineState?.phase === "error" ? inlineState.error : undefined);
            const previous = _seenErrors.get(key);
            if (current === undefined)
            {
                _seenErrors.delete(key);
                continue;
            }
            if (current !== previous)
            {
                _seenErrors.set(key, current);
                instantGroups.delete(group.id);
                openGroups.add(group.id);
            }
        }
    }
});

/** Opens the Advanced panel owning `key` if present and still collapsed. */
export function openAdvancedForKey(key: string): boolean
{
    for (const [group, properties] of groups)
    {
        if (properties.some(([itemKey, property]) => itemKey === key && property.advanced))
        {
            const wasClosed = !openGroups.has(group.id);
            if (wasClosed)
            {
                instantGroups.add(group.id);
                openGroups.add(group.id);
            }
            return wasClosed;
        }
    }
    return false;
}

/** Clears the commands filter so sidebar search can reveal a filtered command row. */
export function clearCommandFilter(): boolean
{
    return Boolean(_commandsSection.current?.clearFilter());
}

function _toggleGroup(groupId: string): void
{
    instantGroups.delete(groupId);
    if (openGroups.has(groupId))
    {
        openGroups.delete(groupId);
    }
    else
    {
        openGroups.add(groupId);
    }
    onClearHighlight?.();
}

function _controlLabel(rawTitle: string, groupTitle: string): string
{
    if ((titleCounts.get(rawTitle) ?? 0) > 1 && groupTitle !== text(extension.name, extension.resourceScope))
    {
        return `${groupTitle} ${rawTitle}`;
    }
    return rawTitle;
}

function _customizedCount(entries: Array<[string, ConfigurationProperty]>): number
{
    let count = 0;
    for (const [key, property] of entries)
    {
        if (!Object.hasOwn(savedValues, key))
        {
            continue;
        }
        const current = savedValues[key];
        if (current === undefined)
        {
            continue;
        }
        const initial = property.default;
        if (current !== initial && JSON.stringify(current) !== JSON.stringify(initial))
        {
            count += 1;
        }
    }
    return count;
}
</script>

{#snippet propertyField(
    key: string,
    property: ConfigurationProperty,
    accessibleLabel: string,
    clearActionStatus: boolean
)}
    {const isDirectory = $derived(property.type === "array" && property.items?.format === "directory")}
    {const rawTitle = $derived(text(property.title, extension.resourceScope))}
    {const inlineState = $derived(inlineActionState?.(key))}
    {const hasInlineError = $derived(inlineState?.phase === "error" && inlineState.error !== null)}
    <SettingsField
        busy={state?.phase.get(key) !== undefined}
        label={accessibleLabel}
        startedAt={state?.startedAt.get(key)}
        progress={state?.progress.get(key)}
        onCommit={() => state?.commit(key)}
    >
        {#if isDirectory}
            <DirectoryList
                paths={values[key] as string[]}
                maximum={property.maxItems ?? 0}
                title={rawTitle}
                label={accessibleLabel}
                titleId={`title-${key}`}
                errorId={(state?.errors.has(key) || hasInlineError) ? `error-${key}` : undefined}
                invalid={Boolean(state?.errors.has(key))}
                description={property.description ? text(property.description, extension.resourceScope) : null}
                errorMessage={state?.errors.get(key)
                ? settingsErrorText(state.errors.get(key)!, localization.locale, value => localization.text(value))
                : null}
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
                label={accessibleLabel}
                placeholder={property.placeholder
                ? text(property.placeholder, extension.resourceScope)
                : undefined}
                id={`setting-${key}`}
                errorId={(state?.errors.has(key) || hasInlineError) ? `error-${key}` : undefined}
                invalid={Boolean(state?.errors.has(key))}
                onChange={value =>
                {
                    if (clearActionStatus)
                    {
                        onClearInlineAction?.(key);
                    }
                    state?.edit(key, value);
                }}
                onCommit={() => state?.commit(key)}
            />
        {/if}
    </SettingsField>
{/snippet}

{#snippet propertyRow(key: string, property: ConfigurationProperty, groupTitle: string)}
    {const isDirectory = $derived(property.type === "array" && property.items?.format === "directory")}
    {
        const isScalar = $derived(
            property.type === "boolean"
                || property.type === "integer"
                || property.type === "integerLimit"
                || property.type === "string"
        )
    }
    {const rawTitle = $derived(text(property.title, extension.resourceScope))}
    {const accessibleLabel = $derived(_controlLabel(rawTitle, groupTitle))}
    {const inlineAction = $derived(propertyActions.get(key))}
    {const fieldError = $derived(state?.errors.get(key))}
    {const actionStatus = $derived(inlineActionState?.(key))}
    <section
        class={["property settings-search-target", {
            directory: isDirectory,
            scalar: isScalar,
            "string-field": property.type === "string"
        }]}
        id={settingsAnchor(extension.id, { kind: "field", key })}
        aria-labelledby={`title-${key}`}
    >
        {#if !isDirectory}<div class="property-copy">
                <div class="property-title">
                    <h3 id={`title-${key}`}>
                        {rawTitle}
                    </h3>
                    {#if property.description}
                        <SettingHint
                            description={text(property.description, extension.resourceScope)}
                            title={rawTitle}
                        />
                    {/if}
                    {#if fieldError}
                        <SettingErrorIndicator
                            id={`error-${key}`}
                            title={rawTitle}
                            message={fieldError
                            ? settingsErrorText(fieldError, localization.locale, value => localization.text(value))
                            : ""}
                        />
                    {:else if actionStatus?.phase === "error" && actionStatus.error}
                        <SettingErrorIndicator
                            id={`error-${key}`}
                            title={rawTitle}
                            message={actionStatus?.error
                            ? operationErrorText(actionStatus.error, localization.locale, value => localization.text(value))
                            : ""}
                        />
                    {/if}
                </div>
            </div>{/if}
        <div class="property-control">
            {#if inlineAction}
                {
                    const inlineTitle = $derived(presentation.actions.text(inlineAction.action.title, localization.locale))
                }
                {const overlayInline = $derived(property.type === "string")}
                <div class={overlayInline ? "property-input-row" : "property-inline-row"}>
                    {@render propertyField(key, property, accessibleLabel, overlayInline)}
                    <span class="inline-action-slot">
                        <InlinePropertyAction
                            action={inlineAction}
                            {presentation}
                            phase={actionStatus?.phase ?? "idle"}
                            lastError={actionStatus?.error ?? null}
                            disabled={!extension.enabled || extension.pending || extension.instanceId === null}
                            label={`${accessibleLabel} ${inlineTitle}`}
                            propertyValue={values[key]}
                            onInvoke={async () =>
                            {
                                await onInvokeInlineAction?.(key, inlineAction.action.id);
                            }}
                        />
                    </span>
                </div>
            {:else}
                {@render propertyField(key, property, accessibleLabel, false)}
            {/if}
        </div>
    </section>
{/snippet}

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
            novalidate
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
            {#if extension.commands.length > 0 && onSaveCommand}
                <ExtensionCommandsSection
                    bind:this={_commandsSection.current}
                    extensionId={extension.id}
                    {resourceOrigin}
                    {platform}
                    commands={extension.commands}
                    {presentation}
                    disabled={extension.pending}
                    busyCommands={busyCommands ?? new Set()}
                    commandErrors={commandErrors ?? new Map()}
                    {onSaveCommand}
                />
            {/if}
            {#if !extension.configurationError && groups.length > 0}
                {#each groups as [group, properties] (group.id)}
                    {const primary = $derived(properties.filter(([, property]) => !property.advanced))}
                    {const advanced = $derived(properties.filter(([, property]) => property.advanced))}
                    {const customized = $derived(_customizedCount(advanced))}
                    {const groupTitle = $derived(text(group.title, extension.resourceScope))}
                    {const isOpen = $derived(openGroups.has(group.id))}
                    {const isInstant = $derived(instantGroups.has(group.id))}
                    {const panelId = $derived(`advanced-panel-${group.id}`)}
                    {const badgeId = $derived(`advanced-badge-${group.id}`)}
                    {const advancedLabel = $derived(localization.text({ message: "settings-advanced" }))}
                    {
                        const advancedAriaLabel = $derived(advancedGroupCount > 1 ? `${groupTitle} ${advancedLabel}` : undefined)
                    }
                    {
                        const resolvedAdvancedAriaLabel = $derived(advancedAriaLabel ?? (customized > 0 ? advancedLabel : undefined))
                    }
                    {
                        const hasGroupIcon = $derived(Boolean(
                            group.icon && (typeof group.icon === "string" || (extension.id && resourceOrigin))
                        ))
                    }
                    <section
                        class="configuration-group"
                        aria-label={groupTitle}
                    >
                        <h2 class={{ "has-icon": hasGroupIcon }}>
                            {#if hasGroupIcon && group.icon}
                                <span class="group-icon" aria-hidden="true">
                                    <ViewItemIcon
                                        icon={group.icon}
                                        extensionId={extension.id}
                                        {resourceOrigin}
                                    />
                                </span>
                            {/if}
                            <span>{groupTitle}</span>
                        </h2>
                        <div class="fields">
                            {#each primary as [key, property] (key)}
                                {@render propertyRow(key, property, groupTitle)}
                            {/each}
                            {#if advanced.length > 0}
                                <div class={["advanced-disclosure", { open: isOpen, instant: isInstant, "after-primary": primary.length > 0 }]}>
                                    <button
                                        type="button"
                                        class="advanced-summary"
                                        aria-expanded={isOpen}
                                        aria-controls={panelId}
                                        aria-label={resolvedAdvancedAriaLabel}
                                        aria-describedby={customized > 0 ? badgeId : undefined}
                                        onclick={() => _toggleGroup(group.id)}
                                    >
                                        <span class="advanced-chevron" aria-hidden="true">
                                            <ChevronDownIcon size={14} strokeWidth={1.7} />
                                        </span>
                                        <span class="advanced-label">{advancedLabel}</span>
                                        {#if customized > 0}
                                            <span class="advanced-badge" id={badgeId}>
                                                {
                                                    localization.text({
                                                        message: "settings-advanced-customized",
                                                        args: { count: customized }
                                                    })
                                                }
                                            </span>
                                        {/if}
                                    </button>
                                    <div class="advanced-panel" id={panelId} inert={!isOpen}>
                                        <div class="advanced-clip">
                                            <div class="advanced-body">
                                                {#each advanced as [key, property] (key)}
                                                    {@render propertyRow(key, property, groupTitle)}
                                                {/each}
                                            </div>
                                        </div>
                                    </div>
                                </div>
                            {/if}
                        </div>
                    </section>
                {/each}
            {/if}
            {#if standaloneActions.length}
                {#key extension.instanceId}
                    <SettingsActions
                        extensionId={extension.id}
                        iconUrl={extension.iconUrl}
                        actions={standaloneActions}
                        {presentation}
                        disabled={!extension.enabled || extension.pending || extension.instanceId === null}
                        onInvoke={(actionId, confirmed) => onInvokeAction(extension.id, extension.instanceId!, actionId, confirmed)}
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
.configuration-group > h2.has-icon { display: inline-flex; align-items: center; gap: 7px; color: var(--text-primary); }
.group-icon { --icon-size: 16px; display: inline-grid; place-items: center; flex-shrink: 0; }
.advanced-disclosure.after-primary, .advanced-body > :global(.property) { border-top: 1px solid var(--border-subtle); }
.advanced-summary { display: flex; align-items: center; gap: var(--space-2); width: 100%; padding: 10px var(--space-4); border: 0; border-radius: 0; background: transparent; font: inherit; text-align: start; cursor: pointer; user-select: none; font-size: var(--settings-description-size); line-height: 1.125rem; color: var(--text-secondary); font-weight: 500; transition: color var(--motion-control) var(--motion-ease), background-color var(--motion-control) var(--motion-ease); }
.advanced-summary:focus-visible { outline: none; background: var(--surface-selected); color: var(--text-primary); }
.advanced-disclosure:not(.open) > .advanced-summary { border-bottom-left-radius: calc(var(--radius-row) - 1px); border-bottom-right-radius: calc(var(--radius-row) - 1px); }
.advanced-disclosure:not(.after-primary) > .advanced-summary { border-top-left-radius: calc(var(--radius-row) - 1px); border-top-right-radius: calc(var(--radius-row) - 1px); }
@media (hover: hover) and (pointer: fine) {
    .advanced-summary:hover { color: var(--text-primary); background: var(--surface-hovered); }
}
.advanced-chevron { display: inline-grid; place-items: center; transform: rotate(-90deg); transition: transform var(--motion-enter) var(--motion-ease); }
.advanced-disclosure.open > .advanced-summary .advanced-chevron { transform: rotate(0deg); }
.advanced-disclosure.open > .advanced-summary { color: var(--text-primary); }
.advanced-panel { display: grid; grid-template-rows: 0fr; opacity: 0; --advanced-panel-opacity-duration: var(--motion-exit); transition: grid-template-rows var(--motion-selection) var(--motion-ease), opacity var(--advanced-panel-opacity-duration) var(--motion-ease); }
.advanced-disclosure.open > .advanced-panel { grid-template-rows: 1fr; opacity: 1; --advanced-panel-opacity-duration: var(--motion-enter); }
.advanced-disclosure.instant > .advanced-panel,
.advanced-disclosure.instant > .advanced-summary .advanced-chevron { transition: none; }
.advanced-clip { min-height: 0; overflow: hidden; }
.advanced-body > :global(.settings-search-target:first-child) { border-top-left-radius: 0; border-top-right-radius: 0; }
:global(:root[data-ui-active="false"]) :is(.advanced-summary, .advanced-chevron, .advanced-panel) { transition: none; }
.advanced-badge { margin-inline-start: auto; padding-inline: 8px; border-radius: 999px; font-size: 11px; white-space: nowrap; color: var(--accent); background: color-mix(in srgb, var(--accent) 12%, transparent); }
.extension-heading { display: flex; align-items: center; gap: 12px; }
.heading-icon { --icon-size: 48px; display: block; flex-shrink: 0; }
.extension-page { max-width: 52rem; margin: 0 auto; padding: var(--space-4) var(--space-6) var(--space-6); }
.extension-page { display: flex; flex-direction: column; min-height: 100%; overflow-wrap: anywhere; }
header { margin-bottom: var(--settings-group-gap); }
h1 { margin: 0; font-size: 20px; line-height: 26px; font-weight: var(--settings-heading-weight); }
p { color: var(--text-secondary); font-size: var(--settings-description-size); line-height: var(--settings-description-line-height); }
form { display: flex; flex: 1; min-height: 0; flex-direction: column; }
@media (prefers-reduced-motion: reduce) { .advanced-summary, .advanced-chevron, .advanced-panel { transition: none; } }
@media (width < 800px) { .extension-page { padding: var(--space-4) var(--space-4) var(--space-6); } }
</style>
