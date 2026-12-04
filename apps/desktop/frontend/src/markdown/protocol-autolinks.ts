import { findAndReplace } from "mdast-util-find-and-replace";

import type { Link, Root } from "mdast";
import type { Extension } from "mdast-util-from-markdown";

// GFM examples 633-635 extend email autolinks with mailto/xmpp prefixes and
// XMPP resource names. The upstream literal-autolink package still lists this
// extension as TODO. Use its supported mdast transform seam, before email linking.
const address =
    "[a-zA-Z0-9.+_-]+@[a-zA-Z0-9_-]+(?:\\.[a-zA-Z0-9_-]+)*\\.[a-zA-Z0-9](?:[a-zA-Z0-9_-]*[a-zA-Z0-9])?(?![a-zA-Z0-9_-])";
const mail = new RegExp(`mailto:${address}`, "gi");
const xmpp = new RegExp(`xmpp:${address}(?:/[a-zA-Z0-9@.]+)?`, "gi");

export const protocolAutolinks: Extension = { transforms: [_transform] };

function _transform(tree: Root): void
{
    findAndReplace(tree, [[mail, _link], [xmpp, _link]], { ignore: ["link", "linkReference"] });
}
function _link(value: string): Link
{
    return { type: "link", url: value, children: [{ type: "text", value }] };
}
