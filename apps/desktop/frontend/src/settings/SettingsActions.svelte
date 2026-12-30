<script lang="ts">
import { operationFailure } from "../localization/operation-errors";
import type { SettingsError } from "./SettingsError";
import type { LocalizedText } from "../generated/LocalizedText";
import type { ExtensionPresentation } from "../localization/ExtensionPresentation";
import { localization } from "../localization/state.svelte";
import { onDestroy } from "svelte";
import { confirmAction } from "../ui/confirmation";
import Button from "../components/ui/Button.svelte";
import type { SettingsAction } from "../generated/SettingsAction";
import SettingHint from "./SettingHint.svelte";
import { settingsAnchor } from "./anchor";

const { extensionId, iconUrl, actions, disabled, onInvoke, onError, presentation }: {
    presentation: ExtensionPresentation;
    extensionId: string;
    iconUrl: string;
    actions: SettingsAction[];
    disabled: boolean;
    onInvoke: (id: string, confirmed: boolean) => Promise<void>;
    onError: (message: SettingsError) => void;
} = $props();
let alive = true;
onDestroy(() =>
{
    alive = false;
});
const variants = { primary: "primary", secondary: "outline", destructive: "danger" } as const;
let invoking = false;
const groups = $derived.by(() =>
{
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const result = new Map<string, { title: LocalizedText | null; entries: SettingsAction[]; }>();
    for (const item of actions)
    {
        const group = item.action.group;
        const id = group?.id ?? "$actions";
        const entry = result.get(id) ?? { title: group?.title ?? null, entries: [] };
        entry.entries.push(item);
        result.set(id, entry);
    }
    return [...result.entries()];
});

async function _invoke(item: SettingsAction): Promise<void>
{
    if (disabled || invoking || !item.action.enabled)
    {
        return;
    }
    invoking = true;
    try
    {
        const prepared = presentation;
        const outcome = item.action.confirmation_title
            ? await confirmAction({
                content: () => ({
                    title: prepared.actions.text(item.action.confirmation_title!, localization.locale),
                    label: prepared.actions.text(item.action.title, localization.locale),
                    message: item.action.confirmation_description
                        ? prepared.actions.text(item.action.confirmation_description, localization.locale)
                        : prepared.text(item.description, localization.locale)
                }),
                destructive: item.action.style === "destructive",
                icon: item.action.icon ? { kind: "symbol", name: item.action.icon } : { kind: "image", url: iconUrl }
            })
            : { confirmed: false, skipFutureConfirmation: false };
        if (
            !alive || disabled || !actions.includes(item) || !item.action.enabled
            || (item.action.confirmation_title && !outcome.confirmed)
        )
        {
            return;
        }
        await onInvoke(item.action.id, outcome.confirmed);
    }
    catch (error)
    {
        onError(operationFailure(error, "invocationUnconfirmed"));
    }
    finally
    {
        invoking = false;
    }
}
</script>

{#each groups as [id, group] (id)}
    <section
        class="action-group"
        aria-label={group.title
        ? presentation.actions.text(group.title, localization.locale)
        : localization.text({ message: "actions-label" })}
    >
        <h2>
            {
                group.title
                ? presentation.actions.text(group.title, localization.locale)
                : localization.text({ message: "actions-label" })
            }
        </h2>
        <div class="fields">
            {#each group.entries as item (item.action.id)}
                {const actionTitle = $derived(presentation.actions.text(item.action.title, localization.locale))}
                <section
                    class="property scalar settings-search-target"
                    id={settingsAnchor(extensionId, { kind: "action", key: item.action.id })}
                >
                    <div class="property-copy">
                        <div class="property-title">
                            <h3 id={`title-action-${item.action.id}`}>{actionTitle}</h3>
                            <SettingHint
                                description={presentation.text(item.description, localization.locale)}
                                title={actionTitle}
                            />
                        </div>
                    </div>
                    <div class="property-control">
                        <Button
                            size="action"
                            variant={variants[item.action.style]}
                            disabled={disabled || !item.action.enabled}
                            onclick={() => _invoke(item)}
                        >
                            {
                                item.buttonLabel
                                ? presentation.text(item.buttonLabel, localization.locale)
                                : actionTitle
                            }
                        </Button>
                    </div>
                </section>
            {/each}
        </div>
    </section>
{/each}

<style>
.action-group > h2 { margin: 0 0 var(--space-2); font-size: var(--settings-description-size); line-height: var(--settings-description-line-height); color: var(--text-secondary); font-weight: var(--settings-heading-weight); }
</style>
