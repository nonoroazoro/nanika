import "../runtime.ts";

import { nanikaProcesses } from "./processes.ts";
import { resetData } from "./reset-data.ts";
import { resolveResetPaths } from "./resolve-reset-paths.ts";

const resetPaths = resolveResetPaths(process.env, process.platform);
console.log("Checking running Nanika processes...");
if (nanikaProcesses().length !== 0)
{
    throw new Error("Stop the running Nanika instance before resetting.");
}
await resetData(resetPaths);
console.log("Removed Nanika data, configuration and caches.");
