import { cp, mkdir } from "node:fs/promises";
import { createRequire } from "node:module";
import { join } from "node:path";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { build } from "vite";

/**
 * Builds verification assets separately from the product frontend.
 *
 * @param root Repository root
 * @param output Owned build directory
 * @param diagnostics Enable development assertions for functional verification, never performance measurements
 */
export async function buildVerificationFrontend(root: string, output: string, diagnostics = false): Promise<void>
{
    const previousEnvironment = process.env.NODE_ENV;
    // Vite derives Svelte compiler and runtime development mode from NODE_ENV.
    process.env.NODE_ENV = diagnostics ? "development" : "production";
    try
    {
        await build({
            mode: diagnostics ? "development" : "production",
            configFile: false,
            logLevel: "warn",
            root: join(root, "apps/desktop/frontend/verification"),
            base: "./",
            plugins: [svelte()],
            resolve: {
                alias: [
                    {
                        find: "decode-named-character-reference",
                        replacement: createRequire(import.meta.url).resolve("decode-named-character-reference")
                    },
                    {
                        find: /^.*\/tauriBridge$/,
                        replacement: join(root, "apps/desktop/frontend/verification/fixtures/tauriBridge.ts")
                    },
                    {
                        find: /^.*\/settingsBridge$/,
                        replacement: join(root, "apps/desktop/frontend/verification/fixtures/settingsBridge.ts")
                    }
                ]
            },
            publicDir: false,
            build: {
                outDir: output,
                emptyOutDir: true,
                target: "es2022",
                chunkSizeWarningLimit: 1_024,
                minify: !diagnostics,
                sourcemap: diagnostics
            }
        });
    }
    finally
    {
        if (previousEnvironment === undefined)
        {
            delete process.env.NODE_ENV;
        }
        else
        {
            process.env.NODE_ENV = previousEnvironment;
        }
    }
    await cp(join(root, "apps/desktop/frontend/verification/markdown/image.svg"), join(output, "image.svg"));
    const providerAssets = join(output, "com.nanika.chat/package/assets/providers");
    await mkdir(providerAssets, { recursive: true });
    await cp(join(root, "apps/extensions/built-in/chat/assets/providers"), providerAssets, { recursive: true });
}
