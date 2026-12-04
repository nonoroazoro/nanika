import { fromMarkdown } from "mdast-util-from-markdown";
import { gfmFromMarkdown } from "mdast-util-gfm";
import { toHast } from "mdast-util-to-hast";
import { cjkFriendlyExtension } from "micromark-extension-cjk-friendly";
import { gfm } from "micromark-extension-gfm";
import remend from "remend";

import type { RootContent } from "hast";

import { protocolAutolinks } from "./protocol-autolinks";

const commonmark = { extensions: [cjkFriendlyExtension()] };
const github = {
    extensions: [gfm(), cjkFriendlyExtension(), { disable: { null: ["emailAutolink"] } }],
    mdastExtensions: [protocolAutolinks, gfmFromMarkdown()]
};

/**
 * Parse a contiguous prefix into inert render nodes. Repair never changes stored source.
 * Raw HTML remains a text-valued node, never an HTML injection instruction.
 * @param source Original message prefix
 * @param streaming Whether the prefix is still incomplete
 * @param dialect Specification profile; chat uses GFM
 */
export function parseMarkdown(source: string, streaming: boolean, dialect: "commonmark" | "gfm" = "gfm"): RootContent[]
{
    const tree = fromMarkdown(streaming ? remend(source) : source, dialect === "gfm" ? github : commonmark);
    const result = toHast(tree, { allowDangerousHtml: true });
    return result.type === "root" ? result.children : [result];
}
