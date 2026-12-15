import { expect, test } from "vitest";

import {
    groupConversationControls,
    selectedControlLabel,
    summarizeConfigControls
} from "../../../src/components/extensions/conversation-config";

import type { ConversationSelect } from "../../../src/generated/ConversationSelect";
import type { LocalizedText } from "../../../src/generated/LocalizedText";

function _text(value: LocalizedText): string
{
    if (typeof value === "string")
    {
        return value;
    }
    return "message" in value ? value.message : JSON.stringify(value);
}

function _select(
    id: string,
    selectedValue: string,
    options: Array<{ title: string; value: string; }>,
    extra?: Partial<Pick<ConversationSelect, "group" | "presentation" | "title">>
): ConversationSelect
{
    return {
        id,
        title: extra?.title ?? id,
        selectedValue,
        options: options.map(opt => ({ value: opt.value, title: opt.title })),
        presentation: extra?.presentation,
        group: extra?.group,
        enabled: true
    };
}

test("groups related controls into one config card while leaving standalone select ungrouped", () =>
{
    const selects: ConversationSelect[] = [
        _select("model", "gemini-4-neon", [
            { value: "gemini-4-neon", title: "Gemini 4 Neon" },
            { value: "__orchestrator__", title: "Orchestrator" }
        ], { group: "model", presentation: "select", title: "Model" }),
        _select("thought_level", "high", [
            { value: "low", title: "Low" },
            { value: "high", title: "High" }
        ], { group: "model", presentation: "scale", title: "Thinking effort" }),
        _select("mode", "default", [
            { value: "default", title: "Default" },
            { value: "auto", title: "Auto" }
        ], { title: "Execution mode" })
    ];

    const groups = groupConversationControls(selects);
    expect(groups).toHaveLength(2);
    expect(groups[0]?.key).toBe("group:model");
    expect(groups[0]?.primary?.id).toBe("model");
    expect(groups[0]?.singleDropdown).toBeNull();
    expect(groups[0]?.controls.map(c => c.id)).toEqual(["model", "thought_level"]);

    expect(groups[1]?.key).toBe("id:mode");
    expect(groups[1]?.primary?.id).toBe("mode");
    expect(groups[1]?.singleDropdown?.id).toBe("mode");

    const summary = summarizeConfigControls(groups[0]?.controls ?? [], _text);
    expect(summary.useDrillDown).toBe(false);
    expect(summary.primaryTitle).toBe("Model");
    expect(summary.primarySelected).toBe("Gemini 4 Neon");
    expect(summary.secondaryBadges).toEqual(["High"]);
    const effortControl = selects[1];
    expect(effortControl).toBeDefined();
    if (effortControl)
    {
        expect(selectedControlLabel(effortControl, _text)).toBe("High");
    }
});

test("enables in-place drill-down only when a card owns at least two select lists", () =>
{
    const multiRole: ConversationSelect[] = [
        _select("planner_model", "opus", [{ value: "opus", title: "Claude Opus" }], {
            group: "model",
            presentation: "select",
            title: "Planner"
        }),
        _select("executor_model", "flash", [{ value: "flash", title: "Gemini Flash" }], {
            group: "model",
            presentation: "select",
            title: "Executor"
        }),
        _select("effort", "medium", [{ value: "medium", title: "Medium" }], {
            group: "model",
            presentation: "scale",
            title: "Effort"
        })
    ];

    const summary = summarizeConfigControls(multiRole, _text);
    expect(summary.useDrillDown).toBe(true);
    expect(summary.selectControls.map(c => c.id)).toEqual(["planner_model", "executor_model"]);
    expect(summary.inlineControls.map(c => c.id)).toEqual(["effort"]);
    expect(summary.primarySelected).toBe("Claude Opus");
    expect(summary.secondaryBadges).toEqual(["Gemini Flash", "Medium"]);
});

test("single inline non-select control and namespace collision stay isolated", () =>
{
    const controls: ConversationSelect[] = [
        _select("effort", "low", [{ value: "low", title: "Low" }, { value: "high", title: "High" }], {
            presentation: "scale",
            title: "Effort"
        }),
        _select("model", "a", [{ value: "a", title: "A" }], {
            presentation: "select",
            title: "Standalone"
        }),
        _select("role", "r1", [{ value: "r1", title: "Role 1" }], {
            group: "model",
            presentation: "select",
            title: "Role"
        })
    ];

    const groups = groupConversationControls(controls);
    expect(groups).toHaveLength(3);
    expect(groups[0]?.key).toBe("id:effort");
    expect(groups[0]?.singleDropdown).toBeNull();
    expect(groups[1]?.key).toBe("id:model");
    expect(groups[1]?.singleDropdown?.id).toBe("model");
    expect(groups[2]?.key).toBe("group:model");
    expect(groups[2]?.primary?.id).toBe("role");
    expect(groups[2]?.singleDropdown).toBeNull();
});

test("normalizes non-binary toggle presentation to select", () =>
{
    const nonBinaryToggle: ConversationSelect[] = [
        _select("mode", "a", [
            { value: "a", title: "A" },
            { value: "b", title: "B" },
            { value: "c", title: "C" }
        ], { group: "model", presentation: "toggle", title: "Mode" })
    ];

    const groups = groupConversationControls(nonBinaryToggle);
    expect(groups[0]?.primary?.id).toBe("mode");

    const summary = summarizeConfigControls(nonBinaryToggle, _text);
    expect(summary.selectControls.map(c => c.id)).toEqual(["mode"]);
    expect(summary.inlineControls).toHaveLength(0);
});
