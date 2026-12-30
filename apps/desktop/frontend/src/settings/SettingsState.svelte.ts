import { SvelteMap, SvelteSet } from "svelte/reactivity";

import { settingsFailure } from "./error-presentation";

import type { SettingsChange } from "./SettingsChange";
import type { SettingsEditResult } from "./SettingsEditResult";
import type { SettingsError } from "./SettingsError";
import type { SettingsResult } from "./SettingsResult";
import type { ProgressPresentation } from "../localization/ProgressPresentation";

/**
 * Owns field edits and accepted operations across navigation and native hiding.
 * One accepted edit per field bounds the queue; the backend owns execution policy.
 */
export class SettingsState<T extends object>
{
    values: T = $state({} as T);
    saved: T = $state.raw({} as T);
    effective: T | null = $state.raw(null);
    readonly phase = new SvelteMap<keyof T, "queued" | "running">();
    readonly progress = new SvelteMap<keyof T, ProgressPresentation>();
    readonly startedAt = new SvelteMap<keyof T, number>();
    readonly errors = new SvelteMap<keyof T, SettingsError>();
    private readonly _write: (change: SettingsChange<T>) => Promise<SettingsResult<T>>;

    private readonly _prepare: (key: keyof T, draft: T[keyof T]) => SettingsEditResult<T[keyof T]>;
    private _pending = Promise.resolve();
    private readonly _uncommitted = new SvelteSet<keyof T>();
    private readonly _drafts = new SvelteSet<keyof T>();
    private readonly _needsConfirmation = new SvelteSet<keyof T>();
    private _confirmed: T;
    private _observation: (() => SettingsResult<T>) | undefined;
    private _refreshing: Promise<void> | undefined;

    constructor(
        initial: SettingsResult<T>,
        write: (change: SettingsChange<T>) => Promise<SettingsResult<T>>,
        prepare: (key: keyof T, draft: T[keyof T]) => SettingsEditResult<T[keyof T]> = (_key, value) => ({ value })
    )
    {
        this.values = structuredClone(initial.values);
        this._confirmed = structuredClone(initial.values);
        if (initial.error)
        {
            for (const key of Object.keys(initial.values) as Array<keyof T>)
            {
                this._needsConfirmation.add(key);
            }
        }
        this.saved = structuredClone(initial.saved);
        this.effective = structuredClone(initial.effective);
        this._write = write;
        this._prepare = prepare;
    }

    /**
     * A suggested or failed value still needs a write when the user explicitly accepts it.
     * @param key Affected field
     * @param error Retained application failure
     */
    requireConfirmation(key: keyof T, error?: SettingsError): void
    {
        this._needsConfirmation.add(key);
        if (error)
        {
            this.effective = null;
            this.errors.set(key, error);
        }
    }

    edit<K extends keyof T>(key: K, value: T[K]): void
    {
        this.values[key] = value;
        this._uncommitted.add(key);
        this._drafts.add(key);
        this.errors.delete(key);
    }

    async change<K extends keyof T>(key: K, value: Required<T>[K]): Promise<void>
    {
        this.edit(key, value);
        await this.commit(key);
    }

    async commit(key: keyof T): Promise<void>
    {
        if (this.phase.has(key) || !this._uncommitted.delete(key))
        {
            return;
        }
        // Settings values are JSON data; snapshotting cannot change their schema type.
        const snapshot: unknown = $state.snapshot(this.values[key]);
        // Compare and submit the same validated value. Input text remains a draft
        // until this boundary, including incomplete numbers and nested edits.
        const prepared = this._prepare(key, snapshot as T[keyof T]);
        if ("error" in prepared)
        {
            this._failure(key, prepared.error);
            return;
        }
        const value = prepared.value;
        // Presentation values come from the backend's persistence policy. Saved values
        // alone cannot prove a no-op after application succeeded but persistence failed.
        if (
            JSON.stringify(value) === JSON.stringify(this.saved[key])
            && JSON.stringify(value) === JSON.stringify(this._confirmed[key])
            && !this._needsConfirmation.has(key)
            && !this._refreshing
        )
        {
            this._drafts.delete(key);
            if (JSON.stringify(snapshot) !== JSON.stringify(value))
            {
                this.values[key] = value;
            }
            return;
        }
        this._drafts.delete(key);
        this.errors.delete(key);
        this.phase.set(key, "queued");
        this.startedAt.set(key, Date.now());
        // The value was read and prepared for this same key; retain that correlation.
        const change = { key, value } as SettingsChange<T>;
        this._pending = this._pending.then(async () => this._run(key, async () => this._write(change)));
        await this._pending;
    }

    /**
     * Commit and await all pending property writes so configuration state is settled.
     * @param requiredKey Optional property key whose validation error aborts follow-up actions
     */
    async flushAll(requiredKey?: keyof T): Promise<boolean>
    {
        while (this.phase.size > 0 || this._uncommitted.size > 0)
        {
            const uncommitted = [...this._uncommitted];
            for (const key of uncommitted)
            {
                if (!this.phase.has(key))
                {
                    await this.commit(key);
                }
            }
            await this._pending;
        }
        return requiredKey !== undefined ? !this.errors.has(requiredKey) : this.errors.size === 0;
    }

    /**
     * Reattaches a running operation from the backend snapshot before input is enabled.
     */
    resume(key: keyof T, completion: Promise<SettingsResult<T>>): void
    {
        this.phase.set(key, "running");
        this._pending = this._run(key, async () => completion);
    }

    commitEdits(): void
    {
        for (const key of this._uncommitted)
        {
            void this.commit(key);
        }
    }

    /**
     * Serializes an external-state read with writes without locking untouched controls.
     * Repeated activation signals share the same read; queued edits keep their draft.
     */
    async refresh(read: () => Promise<SettingsResult<T>>): Promise<void>
    {
        if (this._refreshing)
        {
            return this._refreshing;
        }
        const refresh = this._pending.then(async () =>
        {
            this._reconcile(await read());
        });
        this._pending = refresh.catch(() =>
        {});
        this._refreshing = refresh.finally(() =>
        {
            this._refreshing = undefined;
        });
        return this._refreshing;
    }

    /**
     * Applies the latest authoritative observation after accepted edits settle.
     * The reader is evaluated at delivery so coalesced lifecycle updates stay current.
     */
    observe(read: () => SettingsResult<T>): void
    {
        const queued = this._observation !== undefined;
        this._observation = read;
        if (!queued)
        {
            this._pending = this._pending.then(() =>
            {
                const latest = this._observation;
                this._observation = undefined;
                if (latest)
                {
                    this._reconcile(latest());
                }
            });
        }
    }

    private async _run(key: keyof T, write: () => Promise<SettingsResult<T>>): Promise<void>
    {
        this.phase.set(key, "running");
        this.startedAt.set(key, this.startedAt.get(key) ?? Date.now());
        try
        {
            const result = await write();
            this._reconcile(result, key);
            this._needsConfirmation.delete(key);
            if (result.error)
            {
                this._needsConfirmation.add(key);
                if (!this._uncommitted.has(key))
                {
                    this._failure(key, result.error);
                }
            }
        }
        catch (error)
        {
            const failure = settingsFailure(error);
            // No authoritative outcome replaced this draft. Preserve it across
            // observations; only an explicit edit may retry the operation.
            this._drafts.add(key);
            if (!("code" in failure && failure.code === "rejected"))
            {
                // A lost completion provides no evidence of application or rollback.
                this.effective = null;
            }
            this._needsConfirmation.add(key);
            if (!this._uncommitted.has(key))
            {
                this._failure(key, failure);
            }
        }
        finally
        {
            this.phase.delete(key);
            this.progress.delete(key);
            this.startedAt.delete(key);
            if (this._uncommitted.has(key))
            {
                void this.commit(key);
            }
        }
    }

    private _reconcile(result: SettingsResult<T>, completed?: keyof T): void
    {
        this.saved = result.saved;
        this.effective = result.effective;
        this._confirmed = result.values;
        for (const field of Object.keys(result.values) as Array<keyof T>)
        {
            // Invalid drafts and edits made mid-flight remain owned by the user.
            if (
                ((field === completed && !this._uncommitted.has(field))
                    || (!this.phase.has(field) && !this._drafts.has(field)))
                && JSON.stringify(this.values[field]) !== JSON.stringify(result.values[field])
            )
            {
                this.values[field] = structuredClone(result.values[field]);
            }
        }
    }

    private _failure(key: keyof T, error: SettingsError): void
    {
        this.errors.set(key, error);
        console.error("Settings operation failed", error);
    }
}
