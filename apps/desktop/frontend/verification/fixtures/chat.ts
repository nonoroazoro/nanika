import { chatScope } from "./localization";
import chatIcon from "../../../../extensions/built-in/chat/assets/icon.png?url";
import manifestSource from "../../../../extensions/built-in/chat/manifest.jsonc?raw";
import { configurationProperty } from "../../fixtures/configuration";

import type { ExtensionSettings } from "../../src/generated/ExtensionSettings";
import type { LocalizedText } from "../../src/generated/LocalizedText";

// This fixture uses the admitted manifest's actual fields, not a parallel Chat settings schema.
const manifest = JSON.parse(manifestSource) as {
    contributes: {
        configuration: {
            properties: Record<string, Parameters<typeof configurationProperty>[0]>;
            title: LocalizedText;
        };
    };
};
const properties = Object.fromEntries(
    Object.entries(manifest.contributes.configuration.properties)
        .map(([key, property]) => [key, configurationProperty(property)])
);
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
    application: null,
    configuration: {
        extensionId: chatScope.extensionId,
        revision: 1,
        values,
        saved: values,
        effective: values,
        contribution: { title: manifest.contributes.configuration.title, properties, actions: [], quickMenu: [] }
    }
};
