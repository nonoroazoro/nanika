import { createRequire } from "node:module";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
    root: import.meta.dirname,
    plugins: [svelte(), {
        name: "exclude-development-code",
        apply: "build",
        generateBundle(_options, bundle)
        {
            for (const output of Object.values(bundle))
            {
                if (
                    output.type === "chunk"
                    && Object.keys(output.modules).some(id =>
                    {
                        const path = id.replaceAll("\\", "/");
                        return path.includes("/src/development/") || path.includes("/tooling/")
                            || path.includes("/benchmarks/") || path.includes("/verification/")
                            || path.includes("/fixtures/");
                    })
                )
                {
                    this.error(
                        "Development monitoring, benchmarks and repository tooling must not enter production assets."
                    );
                }
            }
        }
    }],
    // Entity decoding runs in a Worker, where the DOM browser export is unavailable.
    resolve: {
        alias: {
            "decode-named-character-reference": createRequire(import.meta.url).resolve(
                "decode-named-character-reference"
            )
        }
    },
    clearScreen: false,
    optimizeDeps: {
        // Worker imports are discovered only on first message otherwise, which makes
        // Vite re-optimize and reload the entire launcher during history restoration.
        include: [
            "vscode-oniguruma",
            "vscode-textmate",
            "mdast-util-find-and-replace",
            "mdast-util-from-markdown",
            "mdast-util-gfm",
            "mdast-util-to-hast",
            "micromark-extension-cjk-friendly",
            "micromark-extension-gfm",
            "remend"
        ]
    },
    server: {
        port: 1420,
        strictPort: true,
        watch: {
            ignored: ["**/shell/**"]
        }
    },
    build: {
        target: "es2022",
        sourcemap: false
    }
});
