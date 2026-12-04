import type { TextChunk } from "../generated/TextChunk";
import type { TextDocument } from "../generated/TextDocument";

/** Already displayed bytes retain their matching metadata while a newer revision loads. */
export interface ConversationTextSnapshot
{
    chunk: TextChunk;
    document: TextDocument;
}
