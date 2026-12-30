import { confirmAction } from "./confirmation";
import { localization } from "../localization/state.svelte";

import type { Action } from "../generated/Action";
import type { LocalizedText } from "../generated/LocalizedText";
import type { ResultIcon } from "../generated/ResultIcon";
import type { SupportedLocale } from "../generated/SupportedLocale";

export interface ActionConfirmationDecision
{
    invocation: "confirmed";
    disableConfirmation: boolean;
}

/**
 * Resolve optional user confirmation for an action and verify caller authority before invocation.
 * @param options Action metadata, text presentation, optional icon, and post-confirmation authority guard
 */
export async function confirmActionInvocation(options: {
    action: Action;
    authorize: () => boolean;
    confirmationTitle: LocalizedText;
    icon?: ResultIcon | null;
    locale: () => SupportedLocale;
    presentation: { text(value: LocalizedText, locale: SupportedLocale): string; };
}): Promise<ActionConfirmationDecision | null>
{
    const { action, authorize, confirmationTitle, icon, locale, presentation } = options;
    const confirmationDescription = action.confirmation_description;
    const outcome = await confirmAction({
        content: () => ({
            title: presentation.text(confirmationTitle, locale()),
            label: presentation.text(action.title, locale()),
            message: confirmationDescription ? presentation.text(confirmationDescription, locale()) : ""
        }),
        destructive: action.style === "destructive",
        icon: icon ?? null,
        skipOption: action.confirmation_skippable
            ? { label: () => localization.text({ message: "confirmation-dont-ask-again" }) }
            : undefined
    });
    if (!outcome.confirmed || !authorize())
    {
        return null;
    }
    return {
        invocation: "confirmed",
        disableConfirmation: Boolean(action.confirmation_skippable && outcome.skipFutureConfirmation)
    };
}
