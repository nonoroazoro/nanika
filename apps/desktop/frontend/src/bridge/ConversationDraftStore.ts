import { ConversationDraft } from "./ConversationDraft";

import type { ConversationView } from "../generated/ConversationView";

/**
 * Owns unsent text while a live route is covered by a child view.
 * Lifetime follows the host's bounded navigation stack, never an eviction heuristic.
 */
export class ConversationDraftStore
{
    private readonly _routes = new Map<number, {
        binding: string;
        controls: Map<string, ConversationDraft>;
    }>();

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
     * A new binding gets new controllers; old submissions cannot authorize another conversation.
     * @param routeId Host route identity
     * @param view Current conversation publication
     */
    controls(routeId: number, view: ConversationView): ReadonlyMap<string, ConversationDraft>
    {
        let route = this._routes.get(routeId);
        if (route?.binding !== view.binding)
        {
            route = { binding: view.binding, controls: new Map() };
            this._routes.set(routeId, route);
        }
        const inputs = [view.composer, ...(view.rename ? [view.rename] : [])];
        for (const id of route.controls.keys())
        {
            if (!inputs.some(input => input.id === id))
            {
                route.controls.delete(id);
            }
        }
        for (const input of inputs)
        {
            let draft = route.controls.get(input.id);
            if (!draft)
            {
                draft = new ConversationDraft(routeId, view.binding, input.id);
                route.controls.set(input.id, draft);
            }
            draft.update(view);
        }
        return route.controls;
    }
}
