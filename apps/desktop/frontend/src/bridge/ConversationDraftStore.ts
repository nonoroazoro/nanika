import { ConversationDraft } from "./ConversationDraft";

import type { ConversationView } from "../generated/ConversationView";

const MAX_BINDINGS_PER_ROUTE = 16;

/**
 * Owns unsent text per `(routeId, binding)` while a live route or sibling session is active.
 * Lifetime follows the host's bounded navigation stack with a bounded per-route binding LRU.
 */
export class ConversationDraftStore
{
    private readonly _routes = new Map<number, Map<string, Map<string, ConversationDraft>>>();

    /**
     * Release only routes the host has retired, including a return to Root Search.
     * @param routeIds All live routes, including covered parents
     */
    retain(routeIds: readonly number[]): void
    {
        const live = new Set(routeIds);
        for (const id of this._routes.keys())
        {
            if (!live.has(id))
            {
                this._routes.delete(id);
            }
        }
    }

    /**
     * Reconcile controls with their original route and binding authority.
     * Each binding keeps its own controllers; old submissions cannot authorize another conversation.
     * @param routeId Host route identity
     * @param view Current conversation publication
     */
    controls(routeId: number, view: ConversationView): ReadonlyMap<string, ConversationDraft>
    {
        let bindings = this._routes.get(routeId);
        if (!bindings)
        {
            bindings = new Map();
            this._routes.set(routeId, bindings);
        }
        let controls = bindings.get(view.binding);
        if (controls)
        {
            // Refresh LRU order on revisit without dropping sibling conversation drafts.
            bindings.delete(view.binding);
            bindings.set(view.binding, controls);
        }
        else
        {
            controls = new Map();
            bindings.set(view.binding, controls);
            if (bindings.size > MAX_BINDINGS_PER_ROUTE)
            {
                const oldest = bindings.keys().next();
                if (!oldest.done)
                {
                    bindings.delete(oldest.value);
                }
            }
        }
        const inputs = [view.composer, ...(view.rename ? [view.rename] : [])];
        for (const id of controls.keys())
        {
            if (!inputs.some(input => input.id === id))
            {
                controls.delete(id);
            }
        }
        for (const input of inputs)
        {
            let draft = controls.get(input.id);
            if (!draft)
            {
                draft = new ConversationDraft(routeId, view.binding, input.id);
                controls.set(input.id, draft);
            }
            draft.update(view);
        }
        return controls;
    }
}
