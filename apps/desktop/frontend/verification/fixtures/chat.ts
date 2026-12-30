import { chatScope } from "./localization";
import chatIcon from "../../../../extensions/built-in/chat/assets/icon.png?url";
import manifestSource from "../../../../extensions/built-in/chat/manifest.jsonc?raw";
import { configurationProperty } from "../../fixtures/configuration";

import type { ActionIcon } from "../../src/generated/ActionIcon";
import type { ActionStyle } from "../../src/generated/ActionStyle";
import type { ExtensionSettings } from "../../src/generated/ExtensionSettings";
import type { LocalizedText } from "../../src/generated/LocalizedText";
import type { PresentationGroup } from "../../src/generated/PresentationGroup";
import type { SettingsAction } from "../../src/generated/SettingsAction";

interface RawManifestAction
{
    action: {
        allow_default_execution?: boolean;
        group?: PresentationGroup;
        icon?: ActionIcon;
        id: string;
        style?: ActionStyle;
        title: LocalizedText;
    };
    buttonLabel?: LocalizedText;
    description: LocalizedText;
    property?: string;
    successLabel?: LocalizedText;
}

// This fixture uses the admitted manifest's actual fields, not a parallel Chat settings schema.
const manifest = JSON.parse(manifestSource) as {
    contributes: {
        configuration: {
            actions?: RawManifestAction[];
            properties: Record<string, Parameters<typeof configurationProperty>[0]>;
            title: LocalizedText;
        };
    };
};
const properties = Object.fromEntries(
    Object.entries(manifest.contributes.configuration.properties)
        .map(([key, property]) => [key, configurationProperty(property)])
);
const actions: SettingsAction[] = (manifest.contributes.configuration.actions ?? []).map(item => ({
    action: {
        id: item.action.id,
        title: item.action.title,
        ...(item.action.icon ? { icon: item.action.icon } : {}),
        style: item.action.style ?? "secondary",
        enabled: true,
        allow_default_execution: item.action.allow_default_execution ?? false,
        group: item.action.group ?? null
    },
    description: item.description,
    buttonLabel: item.buttonLabel ?? null,
    property: item.property ?? null,
    successLabel: item.successLabel ?? null
}));
const values = Object.fromEntries(Object.entries(properties).map(([key, property]) => [key, property.default]));

export const chat: ExtensionSettings = {
    id: chatScope.extensionId,
    name: { message: "extension-name" },
    resourceScope: chatScope,
    icon: "assets/icon.png",
    iconUrl: chatIcon,
    enabled: true,
    pending: false,
    state: "ready",
    instanceId: 1,
    lifecycleError: null,
    configurationError: null,
    commands: [],
    application: null,
    configuration: {
        extensionId: chatScope.extensionId,
        revision: 1,
        values,
        saved: values,
        effective: values,
        contribution: { title: manifest.contributes.configuration.title, properties, actions, quickMenu: [] }
    }
};
