/**
 * Validated Markdown link destination routed either to the external URL opener
 * or to the host's local-file opener command.
 */
export type MarkdownLink =
    | { displayPath: string; href: string; kind: "local"; target: string; }
    | { href: string; kind: "external"; };
