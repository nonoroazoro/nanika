import { createEmptyHistoryState, registerHistory } from "@lexical/history";
import { registerPlainText } from "@lexical/plain-text";
import {
    $createLineBreakNode,
    $createParagraphNode,
    $createRangeSelection,
    $createTextNode,
    $getRoot,
    $getSelection,
    $isElementNode,
    $isLineBreakNode,
    $isRangeSelection,
    $isTextNode,
    $setSelection,
    COMMAND_PRIORITY_HIGH,
    createEditor,
    HISTORY_PUSH_TAG,
    INPUT_COMMAND,
    INSERT_LINE_BREAK_COMMAND,
    KEY_DOWN_COMMAND,
    SKIP_DOM_SELECTION_TAG
} from "lexical";

import type { BaseSelection, EditorState, LexicalEditor, LexicalNode, PointType } from "lexical";

import { AttachmentNode, createAttachmentNode, isAttachmentNode } from "./AttachmentNode";

import type { ComposerPart } from "./ComposerPart";

/**
 * Owns editing transactions and selection. Svelte never reconciles the editable DOM.
 * Dependency upgrades are verified through the product editor and its native editing contracts.
 */
export class ComposerEditor
{
    readonly element: HTMLDivElement;
    private readonly _editor: LexicalEditor;
    private readonly _dispose: Array<() => void>;
    private _parts: ComposerPart[] = [];
    private _revision = 0;
    private _external = false;

    constructor(
        element: HTMLDivElement,
        onChange: (parts: ComposerPart[]) => void,
        onError: (error: Error) => void,
        onKeyDown: (event: KeyboardEvent) => void
    )
    {
        this.element = element;
        this._editor = createEditor({
            namespace: "nanika-composer",
            nodes: [AttachmentNode],
            onError
        });
        this._editor.setRootElement(element);
        // Lexical needs a block to establish a selection in a newly empty editor.
        this._editor.update(() =>
        {
            $getRoot().append($createParagraphNode());
        }, { discrete: true, tag: SKIP_DOM_SELECTION_TAG });
        this._dispose = [
            this._editor.registerCommand(INPUT_COMMAND, event =>
            {
                // Programmatic or OS edit commands such as execCommand("delete") can clear the DOM
                // and fire `input` with a deleteContent* inputType without an accompanying `beforeinput`.
                const inputType = (event as Partial<InputEvent>).inputType;
                if (
                    typeof inputType === "string"
                    && inputType.startsWith("deleteContent")
                    && !this.element.textContent
                    && !this.element.querySelector("[data-attachment-id]")
                    && this._parts.length > 0
                )
                {
                    const root = $getRoot();
                    root.clear();
                    const paragraph = $createParagraphNode();
                    root.append(paragraph);
                    paragraph.select();
                    return true;
                }
                return false;
            }, COMMAND_PRIORITY_HIGH),
            this._editor.registerCommand(KEY_DOWN_COMMAND, event =>
            {
                onKeyDown(event);
                return event.defaultPrevented;
            }, COMMAND_PRIORITY_HIGH),
            registerPlainText(this._editor),
            registerHistory(this._editor, createEmptyHistoryState(), 300),
            this._editor.registerUpdateListener(({ editorState, dirtyElements, dirtyLeaves }) =>
            {
                if (!dirtyElements.size && !dirtyLeaves.size)
                {
                    return;
                }
                const parts = editorState.read(() => _readParts($getRoot().getChildren()));
                if (JSON.stringify(parts) === JSON.stringify(this._parts))
                {
                    return;
                }
                this._parts = parts;
                this._revision++;
                if (!this._external)
                {
                    onChange(structuredClone(parts));
                }
            })
        ];
    }

    get parts(): ComposerPart[]
    {
        return structuredClone(this._parts);
    }

    get value(): string
    {
        return this._parts.map(part => (part.kind === "text" ? part.text : part.name)).join("");
    }

    get selectionStart(): number
    {
        return composerSelectionOffsets(this._editor.getEditorState()).start;
    }

    get selectionEnd(): number
    {
        return composerSelectionOffsets(this._editor.getEditorState()).end;
    }

    selectEnd(): void
    {
        this._editor.update(() =>
        {
            $getRoot().selectEnd();
        });
    }

    get composing(): boolean
    {
        return this._editor.isComposing();
    }

    focus(): void
    {
        this.element.focus({ preventScroll: true });
        this._editor.focus();
    }

    /**
     * Place an OS drop at its visible caret position, falling back to the document end.
     * @param x CSS viewport horizontal coordinate
     * @param y CSS viewport vertical coordinate
     */
    selectPoint(x: number, y: number): void
    {
        const position = document.caretPositionFromPoint?.(x, y);
        let range: Range | null = null;
        if (position)
        {
            range = document.createRange();
            range.setStart(position.offsetNode, position.offset);
            range.collapse(true);
        }
        else
        {
            // macOS 13 WKWebView exposes the WebKit caret API, not caretPositionFromPoint.
            // eslint-disable-next-line @typescript-eslint/no-deprecated
            range = document.caretRangeFromPoint(x, y);
        }
        this._editor.update(() =>
        {
            if (range && this.element.contains(range.startContainer))
            {
                const selection = $createRangeSelection();
                selection.applyDOMRange(range);
                $setSelection(selection);
            }
            else
            {
                $getRoot().selectEnd();
            }
        }, { discrete: true });
    }

    insertLineBreak(): void
    {
        this._editor.dispatchCommand(INSERT_LINE_BREAK_COMMAND, false);
    }

    /**
     * Restore a draft or clear an acknowledged submission without rewriting live edits.
     * @param parts Authoritative draft content
     */
    setParts(parts: ComposerPart[]): void
    {
        if (JSON.stringify(parts) === JSON.stringify(this._parts))
        {
            return;
        }
        this._external = true;
        try
        {
            this._editor.update(() =>
            {
                const root = $getRoot();
                root.clear();
                const paragraph = $createParagraphNode();
                for (const part of parts)
                {
                    if (part.kind === "file")
                    {
                        paragraph.append(createAttachmentNode(part));
                    }
                    else
                    {
                        part.text.split("\n").forEach((line, index) =>
                        {
                            if (index)
                            {
                                paragraph.append($createLineBreakNode());
                            }
                            if (line)
                            {
                                paragraph.append($createTextNode(line));
                            }
                        });
                    }
                }
                root.append(paragraph);
            }, { discrete: true, tag: SKIP_DOM_SELECTION_TAG });
        }
        finally
        {
            this._external = false;
        }
    }

    /**
     * Capture the insertion point before a native sheet takes focus.
     * @returns A callback that remains safe if editing continued while the sheet was open
     */
    insertion(): (files: Array<Extract<ComposerPart, { kind: "file"; }>>) => void
    {
        const revision = this._revision;
        const saved: BaseSelection | null = this._editor.getEditorState().read(() => $getSelection()?.clone() ?? null);
        return files =>
        {
            this._editor.update(() =>
            {
                if (revision === this._revision && saved)
                {
                    $setSelection(saved.clone());
                }
                let selection = $getSelection();
                if (!$isRangeSelection(selection))
                {
                    selection = $getRoot().selectEnd();
                }
                if ($isRangeSelection(selection))
                {
                    // File insertion is additive, even when native focus restoration selected text.
                    selection.anchor.set(selection.focus.key, selection.focus.offset, selection.focus.type);
                    selection.insertNodes(files.flatMap(file => [createAttachmentNode(file), $createTextNode(" ")]));
                }
            }, { discrete: true, tag: HISTORY_PUSH_TAG });
        };
    }

    /**
     * Remove one reference as an undoable document edit.
     * @param id Draft-local attachment identity
     */
    remove(id: string): void
    {
        this._editor.update(() =>
        {
            for (
                const node of $getRoot().getChildren().flatMap(paragraph =>
                {
                    return $isElementNode(paragraph) ? paragraph.getChildren() : [];
                })
            )
            {
                if (isAttachmentNode(node) && node.attachment.id === id)
                {
                    node.selectNext();
                    node.remove();
                    break;
                }
            }
        }, { discrete: true, tag: HISTORY_PUSH_TAG });
    }

    destroy(): void
    {
        this._dispose.forEach(dispose =>
        {
            dispose();
        });
        this._editor.setRootElement(null);
    }
}

function _readParts(nodes: LexicalNode[]): ComposerPart[]
{
    const parts: ComposerPart[] = [];
    const append = (text: string): void =>
    {
        const last = parts.at(-1);
        if (last?.kind === "text")
        {
            last.text += text;
        }
        else if (text)
        {
            parts.push({ kind: "text", text });
        }
    };
    const visit = (node: LexicalNode): void =>
    {
        if (isAttachmentNode(node))
        {
            parts.push(node.attachment);
        }
        else if ($isTextNode(node))
        {
            append(node.getTextContent());
        }
        else if ($isLineBreakNode(node))
        {
            append("\n");
        }
        else if ($isElementNode(node))
        {
            node.getChildren().forEach(visit);
        }
    };
    nodes.forEach((node, index) =>
    {
        if (index)
        {
            append("\n");
        }
        visit(node);
    });
    return parts;
}

/**
 * Measure selection bounds against the serialized composer value (including line breaks and attachment names).
 * @param state Lexical editor state to inspect
 */
export function composerSelectionOffsets(state: EditorState): { end: number; start: number; }
{
    return state.read(() =>
    {
        const selection = $getSelection();
        if (!$isRangeSelection(selection))
        {
            return { end: 0, start: 0 };
        }
        const startPoint = selection.isBackward() ? selection.focus : selection.anchor;
        const endPoint = selection.isBackward() ? selection.anchor : selection.focus;
        return {
            end: _pointOffset(endPoint),
            start: _pointOffset(startPoint)
        };
    });
}

function _pointOffset(point: PointType): number
{
    let total = 0;
    const visit = (node: LexicalNode): number | null =>
    {
        if (isAttachmentNode(node))
        {
            if (point.key === node.getKey())
            {
                return point.offset > 0 ? total + node.attachment.name.length : total;
            }
            total += node.attachment.name.length;
            return null;
        }
        if ($isTextNode(node))
        {
            const length = node.getTextContent().length;
            if (point.type === "text" && point.key === node.getKey())
            {
                return total + Math.min(point.offset, length);
            }
            total += length;
            return null;
        }
        if ($isLineBreakNode(node))
        {
            if (point.key === node.getKey())
            {
                return point.offset > 0 ? total + 1 : total;
            }
            total += 1;
            return null;
        }
        if ($isElementNode(node))
        {
            const children = node.getChildren();
            const isTarget = point.type === "element" && point.key === node.getKey();
            for (let index = 0; index < children.length; index++)
            {
                if (isTarget && point.offset === index)
                {
                    return total;
                }
                const child = children[index];
                if (!child)
                {
                    continue;
                }
                const found = visit(child);
                if (found !== null)
                {
                    return found;
                }
            }
            if (isTarget)
            {
                return total;
            }
        }
        return null;
    };
    const root = $getRoot();
    const children = root.getChildren();
    const isRootTarget = point.type === "element" && point.key === root.getKey();
    for (let index = 0; index < children.length; index++)
    {
        if (index)
        {
            total += 1;
        }
        if (isRootTarget && point.offset === index)
        {
            return total;
        }
        const child = children[index];
        if (!child)
        {
            continue;
        }
        const found = visit(child);
        if (found !== null)
        {
            return found;
        }
    }
    return total;
}
