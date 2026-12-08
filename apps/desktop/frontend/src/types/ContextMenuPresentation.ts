import type { ContextMenuSection } from "./ContextMenuSection";
import type { Action } from "../generated/Action";
import type { ConfigurationMenu } from "../generated/ConfigurationMenu";
import type { ConfigurationMenuRequest } from "../generated/ConfigurationMenuRequest";
import type { ContextMenuRequest } from "../generated/ContextMenuRequest";
import type { SupportedLocale } from "../generated/SupportedLocale";
import type { ExtensionPresentation } from "../localization/ExtensionPresentation";
import type { TextPresentation } from "../localization/TextPresentation";

export interface ContextMenuPresentation
{
    actions: Action[];
    anchor?: HTMLElement;
    configurationMenu?: { request: ConfigurationMenuRequest; snapshot: ConfigurationMenu; };
    extensionIconUrl?: string;
    heading?: string;
    headingPresentation?: ExtensionPresentation;
    locale?: SupportedLocale;
    position: [number, number] | null;
    presentation?: TextPresentation;
    request: ContextMenuRequest | null;
    resolveSections?: (locale: SupportedLocale) => ContextMenuSection[];
    sections?: ContextMenuSection[];
    settingsExtensionId?: string;
    shortcuts?: Record<string, string[]>;
}
