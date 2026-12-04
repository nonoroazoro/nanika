# Dependency patches

## @preact/signals-core 1.14.5

Lexical 0.53.0 uses this transitive dependency. Tauri freezes `Object.prototype`
before loading the application. Assigning `Signal.prototype.toString` or
`valueOf` with `=` then fails because the inherited properties are non-writable.
The library does not need to modify `Object.prototype`.

The patch defines these two own properties with `Object.defineProperty`, keeping
the same functions and assignment-equivalent descriptors. Source and all four
published JavaScript entry points receive the same correction. No Tauri security
setting is relaxed and no editor API is replaced.

On dependency upgrades, run `lexical-runtime.test.ts` and the Composer browser
verification with the frozen-prototype fixture. Remove this patch when upstream
supports that environment; otherwise regenerate it against the new package and
repeat those checks. Bun applies the version-scoped patch through the lockfile.
