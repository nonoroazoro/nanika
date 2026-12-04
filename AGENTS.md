# Nanika

## Goal

Build an exceptionally high-quality native launcher app.

## Highest Implementation Principles

Modeless interaction, state continuity and the principle of least astonishment govern
all Nanika features and extensions. They take precedence over implementation convenience
and existing designs. Users must not need to understand internal states or coordinate
background work before acting. Keep complexity inside the software.

- **Modeless interaction:** Keep independent actions available while work is running or
  loading. Users can continue editing, submit input, navigate, switch sessions, create
  sessions and hide Nanika without waiting for unrelated operations. Status communicates
  what is happening; it must not become a blanket interaction gate. Handle concurrency,
  request cancellation, coalescing and stale responses internally instead of disabling
  controls for implementation convenience.
- **State continuity:** Navigation and visibility changes do not imply cancellation,
  reset or loss of work. Preserve each session's content and execution state independently:
  running work continues, and stopped work stays stopped until explicitly started again.
  Only explicit user intent, actual task completion or a reported failure changes the
  corresponding execution state. Bind asynchronous results to their owning session,
  regardless of which view is currently visible.
- **Principle of least astonishment:** Give each action a consistent, predictable meaning
  throughout Nanika. Back means back, hide means hide, new means new and stop means stop.
  Do not overload navigation with execution control, repurpose Send as Stop, or introduce
  hidden destructive side effects. Preserve established keyboard and native interaction
  semantics. Explain genuine failures without obstructing unrelated actions.

These are interaction and lifecycle principles, not a blanket requirement to introduce
autosave, crash recovery or persistence into every feature. Reflect authoritative backend
state honestly; never fabricate completion or successful cancellation. Keep necessary
permission, validation and resource boundaries explicit and narrowly scoped. Confirmation
to stop accepted work belongs at extension disable or application quit, not ordinary
navigation, hiding or session creation and switching.

## Core Principle

Before Nanika v1.0:

- Fundamental design flaws must be corrected, even when this requires breaking changes.
- Implement the best solution based on current evidence and understanding.
- Layering patches or workarounds onto a flawed underlying design is strictly prohibited.
- Remove obsolete implementations when their replacements are introduced.
- Keep Nanika-owned protocol, manifest, configuration, database schema and cache versions at v1.

## Requirements

### Workflow

- Follow the user's latest requirements, using current code and tests to establish implementation status.
- Leave changes unstaged unless requested. Use just dev to run the application. Validate only the affected scope by default.

### Architecture

- Support only Windows 10+ and macOS 13+ through platform adapters with a shared contract.
- Rust owns search, supervision, storage, configuration and platform services. Tauri integration belongs in the desktop shell; callers own lifecycle and transaction policy.
- Limit launcher responsibility for App, Scripts and System commands to admission and handoff, then dismiss it. The OS owns System execution.
- Extensions provide domain capabilities under identical built-in and external runtime contracts. Host inventory establishes built-in identity.
- The host renders bounded declarative extension UI. Protect frontend and host-service boundaries through typed bridges, explicit permissions, Rust validation and session/instance-scoped authority.
- Preserve user data and accepted work, report failures explicitly, and bound queued work. New automatic lifecycle or data-management policies require explicit user authorization.

### Chat provider boundary

- Chat is a modeless GUI over provider capabilities. Do not add connection, execution,
  submission or refresh gates to independent user actions. Report provider outcomes honestly.
- Shared Chat code depends on a provider-neutral adapter contract. Each provider implementation
  owns command syntax, completion entries, argument validation, native RPC and configuration
  semantics. Do not interpret Codex commands as universal commands for Claude or another CLI.
- Route input and asynchronous results to their owning provider and conversation. Unsupported
  commands produce explicit errors; never silently convert them into prompts or substitute providers.

### UX and motion

Visual craft, interaction feel and motion are mandatory acceptance criteria alongside
functional correctness for every UI change.

- Use deliberate proportion, spacing, typography, surface hierarchy and state contrast to make Nanika lightweight, precise and recognizable. Reuse shared patterns that serve its interaction goals.
- Preserve native editing, selection, keyboard and window semantics, with immediate feedback, responsive input and stable text/layout.
- Provide purposeful, comfortable animation as required interaction feedback. Keep motion coherent and proportionate, with continuity through interruption and live reduced-motion support.
- Keep hidden UI idle and blocking work off UI/event-loop threads.

Nanika's product principles and native conventions govern how these skills are applied:

- `$find-animation-opportunities`: identify and prioritize useful motion opportunities; propose changes without modifying code.
- `$animate`: implement purposeful motion using the current stack and shared patterns.
- `$review-animations`: review existing or changed motion for interaction feel, timing, interruption, accessibility and performance.

### Validation

- Before running validation, identify the changed modules, affected callers/contracts and the concrete behavior to verify. Choose the smallest sufficient commands and state their scope.
- Do not run repository-wide checks for routine edits. Full-workspace Cargo checks/tests, unfiltered Vitest, global lint/format checks and documentation builds are reserved for an explicit user request or a defined CI/release workflow. A failed scoped check is not a reason to expand to the entire repository.
- Use Cargo package/test filters for Rust, Vitest file filters through Bun for TypeScript, and explicit changed-file paths for lint/format checks. Type-check the smallest owning project when file-level checking would violate framework contracts. Expand to affected dependents only when a shared contract changes.
- Do not rerun already-passing stages after an unrelated failure. Fix the cause and rerun the failed stage plus checks affected by the fix.
- Static checks do not establish UX correctness. UI changes require the relevant interaction, motion, layout and screenshot verification; native behavior requires the relevant native scenario.
- The explicit full-repository entry point is `just check-all`. Do not invoke it, `bun run check:all` or the underlying `--all` script without the full-check condition above.

- Run checks appropriate to the change and preserve zero-extension, extension-equivalence, failure, security, protocol/storage and concurrency coverage.
- Rust functional tests use Cargo; TypeScript functional tests use Vitest through Bun. Keep source and test paths corresponding. Ordinary checks and non-UI benchmarks must not launch browsers or WebViews, and `just check-all` must not run benchmark measurements.
- Use agent-browser with standard Chromium for comprehensive frontend UI/UX verification: DOM/CSS, layout, screenshots, states and page interactions. Prefer headless execution. Do not require a duplicate Tauri pass of these cases or introduce a separate Chrome for Testing workflow.
- Use Tauri for representative performance, resource usage and specific native WebView behavior. Reuse product components and the desktop shell, not separate platform-specific WebView hosts.
- Run final end-to-end acceptance through scripted automation of the real application and backend. Prefer maintained WebDriver implementations over custom drivers. Keep automation plugins and endpoints out of production and performance builds. DOM-generated input does not establish native shortcut, IME or OS focus behavior; report these capabilities separately and explicitly.
- Exercise relevant entry, exit, repeated input, interruption, scrolling and resizing. Native platform claims require execution on that platform; report the actual environment and untested conditions. Browser evidence does not establish native performance or OS input behavior.
- Prefer headless where supported. Explain visible-window exceptions. Hidden native windows are not equivalent to browser headless or representative visible rendering.
- Measure performance changes before and after under comparable workloads, including 60/120 Hz and hidden idle where relevant.
- Resource measurements are best effort and use public APIs only. Report process coverage and metric definitions explicitly; do not label partial RSS as total App memory or add private APIs for exact attribution.
- Application E2E activates through the configured OS shortcut and verifies visible, focused restoration. Test the shared Rust activation contract separately; never use it as a shortcut failure fallback. Do not duplicate activation in Ruby or platform-specific scripts. Own test sessions and processes, isolate test data and instance identity, and clean up on failure or interruption. Workflow commands and native E2E use the shared Rust process supervisor; wait for the entire process group or Windows Job, not only its leader. Exclude test controls from production builds.
- Delete replaced runners, dependencies and compatibility paths. Keep meaningful regression coverage without introducing a generic testing framework.
- Announce desktop control in advance, allow time for the user to stop input, and announce release afterward.

### Backlog

- Record worthwhile ideas deferred from current work in [docs/BACKLOG.md](docs/BACKLOG.md), the sole Markdown file under docs.
- Briefly explain each idea, why it is deferred and when to reconsider it.
- Read the backlog or implement its items only when explicitly requested by the user.
