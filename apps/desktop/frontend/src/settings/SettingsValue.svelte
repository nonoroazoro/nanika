<script lang="ts">
import { localization } from "../localization/state.svelte";
import { validationErrorText } from "./validation-presentation";
import { MAX_CONFIGURATION_STRING_BYTES } from "../generated/limits";
import Button from "../components/ui/Button.svelte";
import Input from "../components/ui/Input.svelte";
import SettingsValue from "./SettingsValue.svelte";
import IntegerLimitSetting from "./IntegerLimitSetting.svelte";
import IntegerSetting from "./IntegerSetting.svelte";
import Switch from "../components/ui/Switch.svelte";
import { emptyValue, fieldTitle } from "./values";
import { stringError } from "./stringValue";
import type { ConfigurationSchema } from "../generated/ConfigurationSchema";
import type { JsonValue } from "../generated/serde_json/JsonValue";

const { schema, value, label, placeholder, id, errorId, invalid = false, onChange, onCommit }: {
    schema: ConfigurationSchema;
    value: JsonValue | undefined;
    label: string;
    placeholder?: string;
    id: string;
    errorId?: string;
    invalid?: boolean;
    onChange: (value: JsonValue) => void;
    onCommit: () => void | Promise<void>;
} = $props();
const array = $derived(Array.isArray(value) ? value : []);
const object = $derived(value && typeof value === "object" && !Array.isArray(value) ? value : {});
let visibleCount = $state(20);
let stringInput = $state<HTMLInputElement>();
const currentStringError = $derived(schema.type === "string" ? stringError(schema, value) : null);
$effect(() =>
    stringInput?.setCustomValidity(validationErrorText(currentStringError, message => localization.text(message)))
);
function _change(next: JsonValue): void
{
    onChange(next);
    onCommit();
}
</script>

{#if schema.type === "boolean"}
    <Switch {id} describedBy={errorId} {label} checked={value === true} onChange={_change} />
{:else if schema.type === "integerLimit"}
    <IntegerLimitSetting {id} {errorId} {schema} {value} {label} {invalid} {onChange} {onCommit} />
{:else if schema.type === "integer"}
    <IntegerSetting {id} {errorId} {schema} {value} {label} {invalid} {onChange} />
{:else if schema.type === "string"}
    <Input
        bind:ref={stringInput}
        {id}
        type="text"
        aria-label={label}
        aria-describedby={errorId}
        {placeholder}
        spellcheck={schema.format !== "path"}
        maxlength={schema.maxLength ?? MAX_CONFIGURATION_STRING_BYTES}
        value={typeof value === "string" ? value : ""}
        oninput={event => onChange(event.currentTarget.value)}
        aria-invalid={invalid || currentStringError !== null ? true : undefined}
    />
{:else if schema.type === "array" && schema.items}
    <div class="array" role="group" aria-label={label} aria-describedby={errorId}>
        {#each array.slice(0, visibleCount) as item, index (index)}
            <div class={["array-item", { structured: schema.items.type === "object" }]}>
                <div class="item-value">
                    <SettingsValue
                        schema={schema.items}
                        value={item}
                        label={localization.text({ message: "settings-array-entry-label", args: { label, index: index + 1 } })}
                        id={`${id}-${index}`}
                        {onCommit}
                        onChange={next => onChange(array.map((current, position) => position === index ? next : current))}
                    />
                </div>
                <Button
                    variant="outline"
                    class="remove"
                    aria-label={localization.text({ message: "settings-array-remove-label", args: { label, index: index + 1 } })}
                    onclick={() => _change(array.filter((_, position) => position !== index))}
                >
                    {localization.text({ message: "settings-array-remove" })}
                </Button>
            </div>
        {/each}
        <div class="array-actions">
            <Button
                variant="outline"
                size="action"
                disabled={array.length >= (schema.maxItems ?? 0)}
                onclick={() =>
                {
                    if (schema.items)
                    {
                        _change([...array, emptyValue(schema.items)]);
                        visibleCount = array.length + 1;
                    }
                }}
            >
                {localization.text({ message: "settings-array-add" })}
            </Button>
            {#if array.length > visibleCount}<Button
                    variant="outline"
                    size="action"
                    onclick={() =>
                    {
                        visibleCount += 20;
                    }}
                >
                    {
                        localization.text({ message: "settings-array-show-more", args: { count: array.length - visibleCount } })
                    }
                </Button>{/if}
            <span>{
                localization.text({ message: "settings-array-count", args: { count: array.length, maximum: schema.maxItems ?? 0 } })
            }</span>
        </div>
    </div>
{:else if schema.type === "object"}
    <div class="object" role="group" aria-label={label} aria-describedby={errorId}>
        {#each Object.entries(schema.properties) as [key, child] (key)}
            <div class="object-field">
                <div class="field-heading">
                    <span>{fieldTitle(key)}</span>
                    {#if !schema.required.includes(key)}
                        <div class="optional">
                            <span>{localization.text({ message: "settings-object-include" })}</span><Switch
                                checked={Object.hasOwn(object, key)}
                                label={localization.text({ message: "settings-object-include-label", args: { field: fieldTitle(key) } })}
                                onChange={checked =>
                                {
                                    const next = { ...object };
                                    if (checked)
                                    {
                                        next[key] = emptyValue(child);
                                    }
                                    else
                                    {
                                        delete next[key];
                                    }
                                    _change(next);
                                }}
                            />
                        </div>
                    {/if}
                </div>
                {#if Object.hasOwn(object, key) || schema.required.includes(key)}
                    <SettingsValue
                        schema={child}
                        value={object[key]}
                        label={localization.text({ message: "settings-object-field-label", args: { label, field: fieldTitle(key) } })}
                        id={`${id}-${key}`}
                        {onCommit}
                        onChange={next => onChange({ ...object, [key]: next })}
                    />
                {/if}
            </div>
        {/each}
    </div>
{/if}

<style>
.optional { display: flex; align-items: center; gap: var(--space-2); }
.array, .object { display: grid; gap: var(--space-3); }
.array-item { display: flex; align-items: flex-start; gap: var(--space-2); }
.array-item.structured { padding: var(--space-2) var(--space-3); border: 1px solid var(--border-subtle); border-radius: var(--radius-row); }
.item-value { flex: 1; min-width: 0; }
.array-item :global(.remove) { flex: 0 0 auto; }
.array-actions, .field-heading { display: flex; align-items: center; justify-content: space-between; gap: var(--space-2); }
.array-actions { justify-content: flex-start; }
.array-actions span, .optional { color: var(--text-secondary); font-size: var(--font-meta); }
.object-field { display: grid; gap: var(--space-2); }
.field-heading { font-size: var(--font-meta); }
</style>
