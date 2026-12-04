import type { Component } from "svelte";

import type { IconProps } from "./IconProps";

/**
 * One mutually exclusive choice inside a segmented control.
 */
export interface SegmentedOption<T extends string = string>
{
    value: T;
    label: string;
    icon?: Component<IconProps>;
    iconOnly?: boolean;
    disabled?: boolean;
}
