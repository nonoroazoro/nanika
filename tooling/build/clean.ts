import "../runtime.ts";

import { fileURLToPath } from "node:url";

import { cleanBuildOutputs, withCleanup } from "./cleanup.ts";

const root = fileURLToPath(new URL("../..", import.meta.url));
await withCleanup(root, async () => cleanBuildOutputs(root));
console.log("Removed build output and caches.");
