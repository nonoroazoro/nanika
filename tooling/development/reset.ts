import "../runtime.ts";

import { isAbsolute, join, parse, resolve } from "node:path";

import { nanikaProcesses } from "./processes.ts";
import { resetData } from "./reset-data.ts";

let directories: string[];
if (process.platform === "darwin")
{
    const home = _requiredDirectory("HOME");
    directories = [
        join(home, "Library", "Application Support", "Nanika"),
        join(home, "Library", "Caches", "Nanika"),
        // Debug executables and bundled apps use different WebKit identities.
        ...["app.nanika", "nanika-desktop"].flatMap(identity => [
            join(home, "Library", "WebKit", identity),
            join(home, "Library", "Caches", identity),
            join(home, "Library", "HTTPStorages", identity),
            join(home, "Library", "Preferences", `${identity}.plist`),
            join(home, "Library", "Saved Application State", `${identity}.savedState`),
            join(home, "Library", "Cookies", `${identity}.binarycookies`)
        ])
    ];
}
else if (process.platform === "win32")
{
    const localData = _requiredDirectory("LOCALAPPDATA");
    directories = [join(localData, "Nanika"), join(localData, "app.nanika")];
}
else
{
    throw new Error(`Unsupported development platform: ${process.platform}`);
}

const dataRoot = directories[0];
if (!dataRoot)
{
    throw new Error("Nanika data directory is unavailable.");
}
console.log("Checking running Nanika processes...");
if (nanikaProcesses().length !== 0)
{
    throw new Error("Stop the running Nanika instance before resetting.");
}
await resetData(dataRoot, directories.slice(1));
console.log("Removed Nanika data, configuration and caches.");

function _requiredDirectory(name: string): string
{
    const value = process.env[name];
    if (!value?.trim() || !isAbsolute(value))
    {
        throw new Error(`${name} must be an absolute directory path.`);
    }
    const directory = resolve(value);
    if (directory === parse(directory).root)
    {
        throw new Error(`${name} must not be a filesystem root.`);
    }
    return directory;
}
