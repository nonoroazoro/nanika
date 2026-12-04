import { DETAIL_TEXT_BATCH_CHARS } from "../generated/limits";

import type { TextDocument } from "../generated/TextDocument";

let _revision = 0;

/**
 * Adapt an already authorized code token to the shared syntax viewport without host reads.
 * @param id Mounted code block identity
 * @param text Exact code text
 */
export function codeSource(id: string, text: string): { chunks: string[]; document: TextDocument; }
{
    const chunks: string[] = [];
    let chunk = "";
    let count = 0;
    for (const character of text)
    {
        if (count === DETAIL_TEXT_BATCH_CHARS)
        {
            chunks.push(chunk);
            chunk = "";
            count = 0;
        }
        chunk += character;
        count++;
    }
    if (chunk || !chunks.length)
    {
        chunks.push(chunk);
    }
    const lines = text.split("\n");
    return {
        document: {
            id,
            revision: String(++_revision),
            utf16Length: text.length,
            totalChunks: chunks.length,
            lineCount: lines.length,
            maxLineLength: lines.reduce((length, line) => Math.max(length, line.length), 0)
        },
        chunks
    };
}
