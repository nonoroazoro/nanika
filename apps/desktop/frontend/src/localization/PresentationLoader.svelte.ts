import { operationFailure } from "./operation-errors";
import { ResourceCache } from "./ResourceCache";

import type { LocalizationResourceRequest } from "../generated/LocalizationResourceRequest";
import type { OperationError } from "../generated/OperationError";
import type { PreparedResources } from "../generated/PreparedResources";

/**
 * Coordinates asynchronous resource bundle preparation with attempt-scoped cancellation and error state.
 */
export class PresentationLoader<Request extends LocalizationResourceRequest>
{
    private readonly _resources: ResourceCache<Request>;
    private _attempt = 0;
    private _preparing = $state(false);
    private _error = $state<OperationError | null>(null);

    /**
     * Create a loader backed by a bounded resource cache.
     * @param read Host resource reader invoked on cache or authority miss
     */
    constructor(read: (request: Request) => Promise<PreparedResources>)
    {
        this._resources = new ResourceCache(read);
    }

    get resources(): ResourceCache<Request>
    {
        return this._resources;
    }

    get preparing(): boolean
    {
        return this._preparing;
    }

    get error(): OperationError | null
    {
        return this._error;
    }

    /**
     * Invalidate any in-flight preparation attempt so stale results are discarded.
     */
    cancel(): void
    {
        this._attempt++;
        this._preparing = false;
    }

    /**
     * Record a resource-preparation failure directly when work is triggered outside {@link run}.
     * @param error Underlying transport or bundle error
     */
    reportError(error: unknown): void
    {
        this._error = operationFailure(error, "localizationReadFailed");
    }

    /**
     * Execute one preparation attempt and publish only if no newer attempt superseded it.
     * @param work Async loader receiving the resource cache and current-attempt predicate
     * @param onSuccess Callback invoked synchronously while still the latest attempt
     */
    async run<T>(
        work: (resources: ResourceCache<Request>, isCurrent: () => boolean) => Promise<T | undefined>,
        onSuccess?: (value: T) => void
    ): Promise<boolean>
    {
        const attempt = ++this._attempt;
        const isCurrent = (): boolean => attempt === this._attempt;
        this._preparing = true;
        let value: T | undefined;
        try
        {
            value = await work(this._resources, isCurrent);
        }
        catch (error)
        {
            if (isCurrent())
            {
                this._error = operationFailure(error, "localizationReadFailed");
                this._preparing = false;
            }
            return false;
        }
        if (!isCurrent() || value === undefined)
        {
            if (isCurrent())
            {
                this._preparing = false;
            }
            return false;
        }
        this._error = null;
        this._preparing = false;
        onSuccess?.(value);
        return true;
    }
}
