/**
 * Compute layout coordinates relative to the document without forcing viewport scroll geometry.
 */
export function documentOffset(element: HTMLElement): { x: number; y: number; }
{
    let x = 0;
    let y = 0;
    let current: HTMLElement | null = element;
    while (current)
    {
        x += current.offsetLeft;
        y += current.offsetTop;
        const parent = current.offsetParent as HTMLElement | null;
        if (parent)
        {
            x += parent.clientLeft;
            y += parent.clientTop;
        }
        current = parent;
    }
    return { x, y };
}
