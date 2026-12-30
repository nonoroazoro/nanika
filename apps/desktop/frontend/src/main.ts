import { mount } from "svelte";

import ConfirmationDialog from "./components/ui/ConfirmationDialog.svelte";
import { uiActivity } from "./ui/activity";

import "./styles/global.css";

const stopActivity = uiActivity.subscribe(activity =>
{
    document.documentElement.dataset.uiActive = String(activity.visible && activity.focused);
});
import.meta.hot?.dispose(stopActivity);

const surface = new URLSearchParams(window.location.search).get("surface");
const isSettings = surface === "settings";
const isOnboarding = surface === "onboarding";
document.documentElement.dataset.surface = isSettings || isOnboarding ? surface : "launcher";

const target = document.getElementById("app");

if (!target)
{
    throw new Error("Nanika frontend mount point is missing");
}

mount(ConfirmationDialog, { target });

// Load only the requested surface to keep Settings out of the launcher search session.
if (isOnboarding)
{
    void import("./Onboarding.svelte").then(({ default: Onboarding }) => mount(Onboarding, { target }));
}
else if (isSettings)
{
    void import("./Settings.svelte").then(({ default: Settings }) => mount(Settings, { target }));
}
else
{
    void import("./App.svelte").then(({ default: App }) => mount(App, { target }));
}

if (import.meta.env.DEV && !isSettings && !isOnboarding)
{
    void import("./development/mount").then(({ mountPerformanceMonitor }) =>
    {
        mountPerformanceMonitor();
    });
}
