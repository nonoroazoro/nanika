import type { IconNode } from "morphicons";

import {
    arrowLeftRight,
    arrowUp,
    folderOpen,
    history,
    lockKeyhole,
    logOut,
    monitorOff,
    moon,
    pencil,
    play,
    plus,
    power,
    rotateCw,
    square,
    trash
} from "../icons/paths";

import type { ActionIcon } from "../../generated/ActionIcon";

// Protocol values select trusted host geometry, never extension-supplied SVG.
const actionSymbols: Record<ActionIcon, IconNode> = {
    "arrow-up": arrowUp,
    "arrow-left-right": arrowLeftRight,
    square,
    plus,
    pencil,
    play,
    history,
    "folder-open": folderOpen,
    "lock-keyhole": lockKeyhole,
    "log-out": logOut,
    "monitor-off": monitorOff,
    moon,
    power,
    "rotate-cw": rotateCw,
    trash
};

/**
 * Resolve the trusted outline icon geometry for a protocol {@link ActionIcon}.
 * @param icon Optional protocol icon name
 */
export function actionIconNode(icon: ActionIcon | null | undefined): IconNode | null
{
    return icon ? actionSymbols[icon] : null;
}
