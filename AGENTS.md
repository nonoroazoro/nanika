# AGENTS.md

Build an exceptionally high-quality native desktop launcher: architecture, code quality, UI/UX, motion, and end-to-end polish share the same acceptance bar as functional correctness.

## Pre-1.0 Policy

Nanika is pre-1.0 (`0.x`) with **zero backward-compatibility obligation** for internal APIs, manifests, configs, IPC protocols, or SQLite schemas/caches.

- **Fix at the root:** Replace flawed designs cleanly instead of layering shims, fallbacks, or workarounds.
- **Lock internal versions at v1:** Keep Nanika-owned protocol, manifest, configuration, database schema, and cache versions at v1.
- **Delete dead code immediately:** Remove obsolete implementations, runners, and dependencies in the same change.
- **Preserve intentional UX:** Never silently revert, remove, or redesign existing user-facing behavior or controls without explicit user confirmation.

## Architecture

- **Fully decoupled extensions:** Extensions own all domain capabilities and run under identical built-in and external runtime contracts. Host inventory establishes built-in identity; the host renders bounded declarative UI and never hardcodes extension-specific logic.
- **Strict host boundaries:** Support Windows 10+ and macOS 13+ through shared platform adapters. Rust owns search, supervision, storage, configuration, and platform services; Tauri desktop shell owns window and IPC integration. Protect every frontend and host-service boundary with typed bridges, explicit permissions, Rust validation, and session/instance-scoped authority.
- **Provider-neutral Chat:** Shared Chat code depends on a provider-neutral adapter contract. Each provider owns its command syntax, completions, argument validation, RPC/protocol, and configuration semantics; never assume one provider's commands apply to another or silently downgrade unsupported commands into prompts.
- **Modeless & stateful interaction:** Independent user actions (editing, steering/submitting, switching/creating sessions, hiding Nanika) stay available while work runs. Navigation and hiding never cancel running work; async results bind to their owning session and reflect authoritative backend state honestly.

## Code Quality

- **Deep modules & cohesive invariants:** Keep state machines cohesive and enforce invariants inside the owning module rather than across callers. Eliminate shallow wrappers, duplicated adapter logic, and test-only hooks in production code.
- **Explicit boundaries & lean hot paths:** Validate untrusted and wire inputs at boundaries, handle errors and cancellation explicitly without silent fallbacks, and avoid redundant allocations on streaming and render hot paths.

## UX & Motion

- **Native visual & interaction craft:** Maintain deliberate proportion, spacing, typography, surface hierarchy, and light/dark contrast with zero layout shift. Preserve native keyboard, IME, selection, and window-focus semantics; keep hidden UI idle and blocking work off UI threads.
- **High-craft motion:** Use purposeful, snappy transitions (`<300ms` for interactive feedback) that interrupt and reverse smoothly from the rendered frame. Animate compositor-friendly properties cleanly (no `transition: all` or layout thrash), and honor `prefers-reduced-motion` and inactive-window states live.

## Verification & Workflow

- Follow the user's latest requirements; treat current code and tests as ground truth. Keep changes unstaged unless requested, and run the app with `just dev`.
- **Scoped checks by default:** Run the smallest sufficient checks for changed modules and affected contracts (Cargo package/test filters, Bun Vitest file filters, explicit lint/format paths, smallest owning type-check). Never rerun already-passing stages after an unrelated fix.
- **Full check (`just check-all`):** Reserved for explicit user requests or CI/release workflows.
- **UI & native acceptance:** Static checks do not prove UX. Use headless Chromium (`just verify-ui`) for frontend DOM/CSS/layout/motion/screenshots; use Tauri (`just verify-native` / `just verify-e2e`) only for native WebView, performance, or OS-level shortcut/IME/focus claims. Exclude test controls from production builds.

## Backlog

- Record deferred worthwhile ideas in [docs/BACKLOG.md](docs/BACKLOG.md) (the sole Markdown file under `docs/`), noting why it is deferred and when to reconsider it.
- Read or implement backlog items only when explicitly requested by the user.
