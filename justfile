set minimum-version := "1.56.0"
set shell := ["bun", "exec"]

default:
    @just --list

# Start the complete desktop application and refuse to activate another build.
dev:
    bun run dev

# Delete all Nanika data, configuration and caches. Use `just reset dev` for a fresh start.
reset:
    bun tooling/development/reset.ts

# Activate an existing development process, rejecting a different target.
activate pid:
    bun tooling/development/activate.ts {{pid}}

# Full repository validation, only when explicitly requested or required by CI/release.
check-all:
    bun run check:all

# Run a scenario in the platform's real Tauri WebView.
verify-native scenario="syntax:rendering":
    bun tooling/verification/native.ts {{scenario}}

# Verify real frontend components in an owned headless Chromium session.
verify-ui *surfaces="settings":
    bun tooling/verification/ui.ts {{surfaces}}

# Drive an isolated real application through WebDriver and native OS input.
verify-e2e scenario="application":
    bun tooling/verification/e2e.ts {{scenario}}

# Measure explicitly; ordinary checks only compile benchmark targets.
bench family *args:
    bun tooling/benchmarks/run.ts {{family}} {{args}}

# Build the current release bundle using the shared Cargo cache.
build:
    bun run build

# Delete build output and caches. Use `just clean dev` to rebuild and start.
clean:
    bun tooling/build/clean.ts

# Bump the release version across Cargo, package.json, Tauri, built-in extensions, and Cargo.lock.
bump target:
    bun tooling/release/bump-version.ts {{target}}

# Verify release state and dispatch the GitHub Actions release workflow (`--prerelease`, `--dry-run`).
release *args:
    bun tooling/release/dispatch.ts {{args}}
