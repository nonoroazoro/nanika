import { confirmAction } from "./confirmation";

import type { Action } from "../generated/Action";
import type { LocalizedText } from "../generated/LocalizedText";
import type { ResultIcon } from "../generated/ResultIcon";
import type { SupportedLocale } from "../generated/SupportedLocale";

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
}): Promise<"confirmed" | null>
{
    const { action, authorize, confirmationTitle, icon, locale, presentation } = options;
    const confirmationDescription = action.confirmation_description;
    const confirmed = await confirmAction({
        content: () => ({
            title: presentation.text(confirmationTitle, locale()),
            label: presentation.text(action.title, locale()),
            message: confirmationDescription ? presentation.text(confirmationDescription, locale()) : ""
        }),
        destructive: action.style === "destructive",
        icon: icon ?? null
    });
    return confirmed && authorize() ? "confirmed" : null;
}
