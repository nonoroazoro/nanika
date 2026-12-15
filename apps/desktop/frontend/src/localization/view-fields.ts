import { actionFields } from "./action-fields";

import type { PresentationField } from "./PresentationField";
import type { ConversationView } from "../generated/ConversationView";
import type { DetailView } from "../generated/DetailView";
import type { ListItem } from "../generated/ListItem";
import type { View } from "../generated/View";

/**
 * Prepare every label in a publication, including its independently delivered selection.
 * Domain documents, file names, and user search text retain their original content.
 * @param view Validated host view snapshot
 */
export function viewFields(view: View): PresentationField[]
{
    if (view.kind === "conversation")
    {
        return _conversationFields(view.conversation);
    }
    if (view.kind === "detail")
    {
        return _detailFields(view.detail);
    }
    const list = view.list;
    const fields: PresentationField[] = [
        { value: list.title, maximum: 256 },
        { value: list.search_placeholder, maximum: 256, allowEmpty: true },
        { value: list.empty_title, maximum: 256 },
        { value: list.empty_description, maximum: 512, allowEmpty: true }
    ];
    if (list.empty_loading)
    {
        fields.push({ value: list.empty_loading, maximum: 128 });
    }
    if (list.empty_configuration)
    {
        fields.push({ value: list.empty_configuration.title, maximum: 128 });
    }
    for (const section of list.sections)
    {
        if (section.title !== null)
        {
            fields.push({ value: section.title, maximum: 256 });
        }
        for (const item of section.items)
        {
            fields.push(..._itemFields(item));
        }
    }
    if (list.selection)
    {
        fields.push(..._itemFields(list.selection.item));
    }
    if (list.detail)
    {
        fields.push(..._detailFields(list.detail));
    }
    for (const option of list.filter?.options ?? [])
    {
        fields.push({ value: option.title, maximum: 128 });
        if (option.group)
        {
            fields.push({ value: option.group, maximum: 128 });
        }
    }
    return fields;
}

function _conversationFields(view: ConversationView): PresentationField[]
{
    const fields: PresentationField[] = [
        { value: view.title, maximum: 256 },
        { value: view.composer.placeholder, maximum: 256, allowEmpty: true },
        ...actionFields(view.actions)
    ];
    if (view.setup)
    {
        fields.push({ value: view.setup.title, maximum: 256 });
        if (view.setup.recentLoading !== undefined)
        {
            fields.push({ value: view.setup.recentLoading, maximum: 128 });
        }
        if (view.setup.recentSection)
        {
            fields.push({ value: view.setup.recentSection.title, maximum: 128 });
            for (const item of view.setup.recentSection.items)
            {
                fields.push({ value: item.title, maximum: 256 });
            }
        }
    }
    for (const select of view.selects)
    {
        fields.push({ value: select.title, maximum: 128 });
        for (const option of select.options)
        {
            fields.push({ value: option.title, maximum: 128 });
            if (option.group)
            {
                fields.push({ value: option.group, maximum: 128 });
            }
        }
    }
    for (const entry of view.summary ?? [])
    {
        fields.push({ value: entry.title, maximum: 128 }, { value: entry.value, maximum: 512 });
    }
    for (const entry of view.metadata)
    {
        fields.push({ value: entry.title, maximum: 128 }, { value: entry.value, maximum: 4096 });
    }
    if (view.rename)
    {
        fields.push({ value: view.rename.placeholder, maximum: 256, allowEmpty: true });
    }
    if (view.loading)
    {
        fields.push({ value: view.loading, maximum: 256 });
    }
    if (view.disabledReason)
    {
        fields.push({ value: view.disabledReason, maximum: 512 });
    }
    if (view.operation?.state.kind === "failed")
    {
        fields.push({ value: view.operation.state.message, maximum: 2048 });
    }
    for (const permission of view.permissions)
    {
        fields.push({ value: permission.description, maximum: 2048 });
        if (permission.details !== null)
        {
            fields.push({ value: permission.details, maximum: 2048 });
        }
        for (const option of permission.options)
        {
            fields.push({ value: option.title, maximum: 128 });
        }
    }
    return fields;
}

function _itemFields(item: ListItem): PresentationField[]
{
    const fields = [{ value: item.title, maximum: 512 }, ...actionFields(item.actions)];
    if (item.subtitle !== null)
    {
        fields.push({ value: item.subtitle, maximum: 512, allowEmpty: true });
    }
    return fields;
}

function _detailFields(detail: DetailView): PresentationField[]
{
    const fields = actionFields(detail.actions);
    if (detail.title !== null)
    {
        fields.push({ value: detail.title, maximum: 512, allowEmpty: true });
    }
    if (detail.content.kind === "image")
    {
        fields.push({ value: detail.content.alternative_text, maximum: 512 });
    }
    for (const entry of detail.metadata)
    {
        fields.push(
            { value: entry.title, maximum: 256 },
            { value: entry.value, maximum: 2048, allowEmpty: true }
        );
    }
    return fields;
}
