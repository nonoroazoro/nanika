<script lang="ts">
import { createAttachmentKey } from "svelte/attachments";

import { actionIconNode } from "../components/extensions/action-icons";
import MorphIcon from "../components/icons/MorphIcon.svelte";
import { check, play, rotateCw, x } from "../components/icons/paths";
import { motionAvailability } from "../components/motion/policy";
import Button from "../components/ui/Button.svelte";
import { operationErrorText } from "../localization/operation-errors";
import { localization } from "../localization/state.svelte";
import SettingTooltip from "./SettingTooltip.svelte";

import type { Attachment } from "svelte/attachments";
import type { OperationError } from "../generated/OperationError";
import type { SettingsAction } from "../generated/SettingsAction";
import type { ExtensionPresentation } from "../localization/ExtensionPresentation";

const spinKey = createAttachmentKey();

const {
    action,
    presentation,
    phase = "idle",
    lastError = null,
    disabled,
    label,
    propertyValue,
    onInvoke
}: {
    action: SettingsAction;
    presentation: ExtensionPresentation;
    phase?: "idle" | "running" | "success" | "error";
    lastError?: OperationError | null;
    disabled: boolean;
    label: string;
    propertyValue: unknown;
    onInvoke: () => Promise<void>;
} = $props();

const isEmpty = $derived(
    typeof propertyValue === "string"
        ? propertyValue.trim().length === 0
        : propertyValue === null || propertyValue === undefined
);
const isDisabled = $derived(disabled || !action.action.enabled || isEmpty);

const idleIcon = $derived(actionIconNode(action.action.icon) ?? play);
const phaseIcons = $derived(
    {
        idle: idleIcon,
        running: rotateCw,
        success: check,
        error: x
    } as const
);
const currentIcon = $derived(phaseIcons[phase]);
const actionTitle = $derived(presentation.actions.text(action.action.title, localization.locale));
const successMessage = $derived(
    action.successLabel ? presentation.text(action.successLabel, localization.locale) : null
);
const errorMessage = $derived(
    phase === "error" && lastError
        ? operationErrorText(lastError, localization.locale, value => localization.text(value))
        : null
);
const tooltipText = $derived.by(() =>
{
    if (errorMessage)
    {
        return errorMessage;
    }
    if (phase === "success")
    {
        return successMessage ?? actionTitle;
    }
    return isDisabled ? null : actionTitle;
});

const spinMotion: Attachment<HTMLElement> = element =>
{
    let animation: Animation | undefined;
    const unsubscribe = motionAvailability().subscribe(enabled =>
    {
        animation?.cancel();
        animation = undefined;
        if (enabled)
        {
            animation = element.animate(
                [{ transform: "rotate(0deg)" }, { transform: "rotate(360deg)" }],
                { duration: 720, iterations: Infinity }
            );
        }
    });
    return () =>
    {
        unsubscribe();
        animation?.cancel();
    };
};

async function _handleClick(): Promise<void>
{
    if (isDisabled || phase === "running")
    {
        return;
    }
    await onInvoke();
}
</script>

<span class="sr-only" role="status" aria-atomic="true">
    {phase === "success" ? (successMessage ?? actionTitle) : ""}
</span>

<SettingTooltip
    text={tooltipText}
    disabled={!tooltipText}
    triggerDisabled={isDisabled}
    disableHoverableContent={phase !== "error"}
    disableCloseOnTriggerClick={false}
    contentClass={[
        phase === "error" && "is-error",
        phase === "success" && "is-success"
    ]}
    onTriggerClick={_handleClick}
>
    {#snippet trigger(props)}
        <Button
            {...props}
            variant="ghost"
            size="content"
            class={[
                "inline-property-action",
                phase === "running" && "is-running",
                phase === "error" && "is-error"
            ]}
            data-status={phase !== "idle" ? phase : undefined}
            disabled={isDisabled}
            aria-busy={phase === "running" || undefined}
            aria-disabled={phase === "running" || undefined}
            aria-label={label}
        >
            <span
                {...{ [spinKey]: phase === "running" ? spinMotion : undefined }}
                class="inline-action-icon"
                aria-hidden="true"
            >
                <MorphIcon
                    icon={currentIcon}
                    size={14}
                    strokeWidth={1.8}
                    spring={{ stiffness: 320, damping: 28 }}
                />
            </span>
        </Button>
    {/snippet}
</SettingTooltip>

<style>
:global(.ui-button.inline-property-action) {
    position: relative;
    flex-shrink: 0;
    width: 1.625rem;
    height: 1.625rem;
    min-width: 1.625rem;
    min-height: 0;
    padding: 0;
    border-radius: calc(var(--control-radius) - 2px);
    background: transparent;
    color: var(--text-success);
}

:global(.ui-button.inline-property-action)::after {
    content: "";
    position: absolute;
    inset: -3px;
}

@media (hover: hover) and (pointer: fine) {
    :global(.ui-button.inline-property-action:hover:not(:disabled, [aria-disabled="true"])) {
        background: var(--surface-success);
        color: var(--text-success);
    }

    :global(.ui-button.inline-property-action.is-error:hover:not(:disabled, [aria-disabled="true"])) {
        background: var(--surface-danger-hover);
        color: var(--text-danger);
    }
}

:global(.ui-button.inline-property-action:focus-visible) {
    background: var(--surface-success);
    color: var(--text-success);
}

:global(.ui-button.inline-property-action.is-running) {
    color: var(--text-secondary);
}

:global(.ui-button.inline-property-action.is-running:focus-visible) {
    background: var(--surface-selected);
    color: var(--text-secondary);
}

:global(.ui-button.inline-property-action.is-error) {
    color: var(--text-danger);
}

:global(.ui-button.inline-property-action.is-error:focus-visible) {
    background: var(--surface-danger-hover);
    color: var(--text-danger);
}

:global(.ui-button.inline-property-action:disabled) {
    color: var(--text-tertiary);
    opacity: 0.55;
}

.inline-action-icon {
    display: inline-grid;
    place-items: center;
    flex-shrink: 0;
}
</style>
