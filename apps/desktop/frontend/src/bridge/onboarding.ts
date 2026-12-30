import { invokeCommand } from "./invokeCommand";
import { hostSettingsFailure } from "../settings/host-settings-errors";

export const onboarding = {
    read: async () => invokeCommand("read_onboarding"),
    show: async (visible: boolean) => invokeCommand("set_onboarding_visible", { visible }),
    save: async (value: string | null) =>
    {
        const result = await invokeCommand("save_host_settings", { request: { key: "launcherShortcut", value } });
        if (result.error || result.saved.launcherShortcut !== value || result.effective?.launcherShortcut !== value)
        {
            throw Object.assign(new Error("Shortcut save failed"), hostSettingsFailure(result.error));
        }
    }
};
