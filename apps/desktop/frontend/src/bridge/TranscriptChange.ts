import type { TranscriptEntry } from "../generated/TranscriptEntry";

/**

 * An atomically accepted source checkpoint: unchanged records keep their identity.

 */
export interface TranscriptChange
{
    reset: boolean;
    entries: readonly TranscriptEntry[];
    count: number;
}
