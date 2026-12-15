import { mount } from "svelte";

import { readComposerText } from "./composer-text";
import ConfirmationDialog from "../src/components/ui/ConfirmationDialog.svelte";
import { TextSegment } from "../src/syntax/TextSegment";
import { uiActivity } from "../src/ui/activity";

import "../src/styles/global.css";

const errors: string[] = [];
Object.assign(window, { verificationErrors: errors, TextSegment, readComposerText });
window.addEventListener("error", event =>
{
    errors.push(event.message);
});
window.addEventListener("unhandledrejection", event =>
{
    errors.push(String(event.reason));
});

const target = document.getElementById("app");
if (!target)
{
    throw new Error("Verification root is missing.");
}
const params = new URLSearchParams(location.search);
const surface = params.get("surface") ?? "syntax";
document.documentElement.dataset.surface = surface === "settings" ? "settings" : "launcher";
uiActivity.subscribe(activity =>
{
    document.documentElement.dataset.uiActive = String(activity.visible && activity.focused);
});
mount(ConfirmationDialog, { target });
if (surface === "markdown")
{
    const { default: MarkdownSurface } = await import("./markdown/MarkdownSurface.svelte");
    mount(MarkdownSurface, { target });
}
else if (surface === "syntax")
{
    const { default: SyntaxSurface } = await import("./syntax/SyntaxSurface.svelte");
    mount(SyntaxSurface, { target });
}
else if (surface === "settings")
{
    const { finishInvocationFailure } = await import("./fixtures/invocation");
    Object.assign(window, { finishInvocationFailure });
    const { default: Settings } = await import("../src/Settings.svelte");
    const {
        changeSettingsLanguage,
        finishSettingsProgress,
        publishForeignProgress,
        publishLifecycleFailure,
        finishLifecycleFailure,
        failNextSettingsWrite,
        failNextProxyTest,
        releaseSettingsWrite,
        setStartupReadFailure,
        settingsBridge
    } = await import(
        "./fixtures/settingsBridge"
    );
    Object.assign(window, {
        changeSettingsLanguage,
        finishSettingsProgress,
        publishForeignProgress,
        publishLifecycleFailure,
        finishLifecycleFailure,
        failNextSettingsWrite,
        failNextProxyTest,
        releaseSettingsWrite,
        setStartupReadFailure
    });
    mount(Settings, { target, props: { bridge: settingsBridge } });
}
else if (surface === "launcher")
{
    const { finishInvocationFailure } = await import("./fixtures/invocation");
    Object.assign(window, { finishInvocationFailure });
    const { default: App } = await import("../src/App.svelte");
    const {
        changeLauncherLanguage,
        failNextConfigurationSave,
        allowTextRead,
        completeViewFailure,
        setCatalogWarning,
        completeConversationRestore,
        publishConversationFeedback,
        publishActivityPhase,
        publishSubmissionReply,
        publishContinuousTranscript,
        publishConversationStatus,
        tauriBridge
    } = await import(
        "./fixtures/tauriBridge"
    );
    const { failNextLocalizationRead } = await import("./fixtures/localization");
    Object.assign(window, {
        changeLauncherLanguage,
        failNextLocalizationRead,
        failNextConfigurationSave,
        allowTextRead,
        completeViewFailure,
        setCatalogWarning,
        completeConversationRestore,
        publishConversationFeedback,
        publishActivityPhase,
        publishSubmissionReply,
        publishContinuousTranscript,
        publishConversationStatus
    });
    mount(App, { target, props: { bridge: tauriBridge } });
}
else
{
    throw new Error(`Unknown verification surface: ${surface}`);
}

if (new URLSearchParams(location.search).has("native"))
{
    void import("./native").then(async ({ runNative }) => runNative());
}
