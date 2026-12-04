/** Mutually exclusive ownership of conversation scrolling. Geometry is measured separately. */
export type ConversationScrollMode =
    | { id: string; kind: "question"; }
    | { kind: "following"; }
    | { kind: "latest"; }
    | { kind: "reading"; };
