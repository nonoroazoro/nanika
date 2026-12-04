import { $applyNodeReplacement, DecoratorNode } from "lexical";

import type { LexicalNode, NodeKey, SerializedLexicalNode } from "lexical";

import { x } from "../icons/paths";

import type { ComposerPart } from "./ComposerPart";

type FilePart = Extract<ComposerPart, { kind: "file"; }>;
type SerializedAttachment = { attachment: FilePart; } & SerializedLexicalNode;

/**
 * An indivisible inline reference. Paths stay in the draft model, never in editable HTML.
 */
export class AttachmentNode extends DecoratorNode<null>
{
    private _attachment: FilePart;

    constructor(attachment: FilePart, key?: NodeKey)
    {
        super(key);
        this._attachment = { ...attachment };
    }

    static getType(): string
    {
        return "nanika-attachment";
    }

    static clone(node: AttachmentNode): AttachmentNode
    {
        return new AttachmentNode(node._attachment, node.__key);
    }

    static importJSON(value: SerializedAttachment): AttachmentNode
    {
        return createAttachmentNode(value.attachment);
    }

    get attachment(): FilePart
    {
        return { ...this.getLatest()._attachment };
    }

    createDOM(): HTMLElement
    {
        const element = document.createElement("span");
        element.contentEditable = "false";
        const label = document.createElement("span");
        label.textContent = this._attachment.name;
        element.append(label);
        const remove = document.createElement("button");
        remove.type = "button";
        remove.tabIndex = -1;
        remove.dataset.removeAttachment = this._attachment.id;
        remove.setAttribute("aria-label", `Remove ${this._attachment.name}`);
        const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        for (
            const [name, value] of Object.entries({
                width: "12",
                height: "12",
                viewBox: "0 0 24 24",
                fill: "none",
                stroke: "currentColor",
                "stroke-width": "1.7",
                "stroke-linecap": "round",
                "aria-hidden": "true"
            })
        )
        {
            icon.setAttribute(name, value);
        }
        for (const [tag, attributes] of x)
        {
            const shape = document.createElementNS("http://www.w3.org/2000/svg", tag);
            for (const [name, value] of Object.entries(attributes))
            {
                shape.setAttribute(name, String(value));
            }
            icon.append(shape);
        }
        remove.append(icon);
        element.append(remove);
        element.className = "composer-attachment";
        element.dataset.attachmentId = this._attachment.id;
        element.title = this._attachment.path;
        element.setAttribute("aria-label", this._attachment.name);
        return element;
    }

    updateDOM(): false
    {
        return false;
    }

    decorate(): null
    {
        return null;
    }

    getTextContent(): string
    {
        return this.attachment.name;
    }

    isInline(): true
    {
        return true;
    }

    exportJSON(): SerializedAttachment
    {
        return { ...super.exportJSON(), type: AttachmentNode.getType(), version: 1, attachment: this.attachment };
    }
}

/**
 * Insert an atomic attachment into the current Lexical transaction.
 * @param attachment Selected local file metadata
 */
export function createAttachmentNode(attachment: FilePart): AttachmentNode
{
    return $applyNodeReplacement(new AttachmentNode(attachment));
}

/**
 * Narrow an editor node without exposing the editor implementation to callers.
 * @param node Candidate node
 */
export function isAttachmentNode(node: LexicalNode | null | undefined): node is AttachmentNode
{
    return node instanceof AttachmentNode;
}
