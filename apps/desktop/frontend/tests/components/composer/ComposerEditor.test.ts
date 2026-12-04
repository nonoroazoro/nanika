import {
    $createLineBreakNode,
    $createParagraphNode,
    $createRangeSelection,
    $createTextNode,
    $getRoot,
    $setSelection,
    createEditor
} from "lexical";
import { expect, test } from "vitest";

import { AttachmentNode, createAttachmentNode } from "../../../src/components/composer/AttachmentNode";
import { composerSelectionOffsets } from "../../../src/components/composer/ComposerEditor";

test("composerSelectionOffsets tracks multiline linebreaks, paragraphs, attachments, and backward ranges", () =>
{
    const editor = createEditor({
        namespace: "composer-selection-test",
        nodes: [AttachmentNode],
        onError: error =>
        {
            throw error;
        }
    });

    let firstParagraphKey = "";
    let prefixKey = "";

    editor.update(() =>
    {
        const root = $getRoot();
        root.clear();
        const firstParagraph = $createParagraphNode();
        const prefix = $createTextNode("abc");
        const suffix = $createTextNode("xy");
        const attachment = createAttachmentNode({
            kind: "file",
            id: "file-1",
            name: "pic.png",
            path: "/tmp/pic.png",
            size: 42,
            image: true
        });
        firstParagraph.append(prefix, $createLineBreakNode(), attachment, suffix);
        const secondParagraph = $createParagraphNode();
        const tail = $createTextNode("z!");
        secondParagraph.append(tail);
        root.append(firstParagraph, secondParagraph);
        firstParagraphKey = firstParagraph.getKey();
        prefixKey = prefix.getKey();

        // Selection inside suffix of first paragraph ("abc\npic.pngxy" -> offset 12) through second paragraph ("z!" -> 13 + 1 + 1 = 15)
        const forward = $createRangeSelection();
        forward.anchor.set(suffix.getKey(), 1, "text");
        forward.focus.set(tail.getKey(), 1, "text");
        $setSelection(forward);
    }, { discrete: true });

    expect(composerSelectionOffsets(editor.getEditorState())).toEqual({ start: 12, end: 15 });

    editor.update(() =>
    {
        const selection = $createRangeSelection();
        // Backward selection across attachment element boundary (child index 2 in first paragraph = 4) and prefix offset 1
        selection.anchor.set(firstParagraphKey, 2, "element");
        selection.focus.set(prefixKey, 1, "text");
        $setSelection(selection);
    }, { discrete: true });

    expect(composerSelectionOffsets(editor.getEditorState())).toEqual({ start: 1, end: 4 });
});
