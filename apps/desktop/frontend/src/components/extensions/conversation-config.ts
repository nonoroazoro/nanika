import type { ConversationSelect } from "../../generated/ConversationSelect";
import type { LocalizedText } from "../../generated/LocalizedText";

export interface ConversationControlGroup
{
    key: string;
    controls: ConversationSelect[];
    primary: ConversationSelect | undefined;
    singleDropdown: ConversationSelect | null;
}

export interface ConversationConfigSummary
{
    selectControls: ConversationSelect[];
    inlineControls: ConversationSelect[];
    primary: ConversationSelect | undefined;
    useDrillDown: boolean;
    primaryTitle: string;
    primarySelected: string;
    secondaryBadges: string[];
}

/**
 * Resolves the display label for the active option of a {@link ConversationSelect}.
 * @param control Conversation select control
 * @param renderText Presenter formatting a {@link LocalizedText} value
 */
export function selectedControlLabel(
    control: ConversationSelect,
    renderText: (value: LocalizedText) => string
): string
{
    const found = control.options.find(option => option.value === control.selectedValue);
    return found ? renderText(found.title) : control.selectedValue;
}

function _effectivePresentation(
    control: ConversationSelect
): NonNullable<ConversationSelect["presentation"]>
{
    const presentation = control.presentation ?? "select";
    if (presentation === "toggle" && control.options.length !== 2)
    {
        return "select";
    }
    return presentation;
}

/**
 * Groups conversation selects by explicit `group` or unique `id` namespace while preserving publication order.
 * @param selects Bounded selects published by the conversation view
 */
export function groupConversationControls(selects: readonly ConversationSelect[]): ConversationControlGroup[]
{
    const grouped = new Map<string, ConversationSelect[]>();
    for (const select of selects)
    {
        const key = select.group ? `group:${select.group}` : `id:${select.id}`;
        const entries = grouped.get(key) ?? [];
        entries.push(select);
        grouped.set(key, entries);
    }
    return Array.from(grouped, ([key, controls]) =>
    {
        const selectControls = controls.filter(control => _effectivePresentation(control) === "select");
        const primary = selectControls[0] ?? controls[0];
        const first = controls[0];
        const singleDropdown =
            first && !first.group && controls.length === 1 && _effectivePresentation(first) === "select"
                ? first
                : null;
        return { key, controls, primary, singleDropdown };
    });
}

/**
 * Computes trigger pill summary and drill-down mode for a cohesive group of controls.
 * @param controls Controls belonging to one {@link ConversationControlGroup}
 * @param renderText Presenter formatting a {@link LocalizedText} value
 */
export function summarizeConfigControls(
    controls: readonly ConversationSelect[],
    renderText: (value: LocalizedText) => string
): ConversationConfigSummary
{
    const selectControls = controls.filter(control => _effectivePresentation(control) === "select");
    const inlineControls = controls.filter(control => _effectivePresentation(control) !== "select");
    const primary = selectControls[0] ?? controls[0];
    const useDrillDown = selectControls.length >= 2;
    const primaryTitle = primary ? renderText(primary.title) : "";
    const primarySelected = primary ? selectedControlLabel(primary, renderText) : "";
    const secondaryBadges = controls
        .filter(control => control.id !== primary?.id)
        .map(control => selectedControlLabel(control, renderText))
        .filter(Boolean);
    return {
        selectControls,
        inlineControls,
        primary,
        useDrillDown,
        primaryTitle,
        primarySelected,
        secondaryBadges
    };
}
