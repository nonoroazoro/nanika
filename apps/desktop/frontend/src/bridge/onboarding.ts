import { invokeCommand } from "./invokeCommand";

export const onboarding = {
    read: async () => invokeCommand("read_onboarding"),
    present: async () => invokeCommand("present_onboarding"),
    complete: async (shortcut: string | null) => invokeCommand("complete_onboarding", { shortcut }),
    cancel: async () => invokeCommand("cancel_onboarding")
};
