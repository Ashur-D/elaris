# Elaris

Elaris is a Rust browser for macOS and Linux. Use [SETUP.md](SETUP.md) for UI-only, native Ladybird and Docker builds.

## Task prompt

- **Objective** — What should change for the user, and what must keep working?
- **Deliverables** — Which behavior, files or findings should the task produce?
- **Acceptance criteria** — Which examples, tests or observations demonstrate success?

Example: “Fix keyboard focus after closing the active tab. Include a regression test. With two tabs open, close one with the keyboard and verify the remaining tab accepts keyboard input without a click.”

## Project constraints

- Keep changes focused. Reuse Elaris UI components and tokens, separate browser state from rendering and isolate platform code under `src/platform/`.
- Keep default `cargo run` independent of Ladybird. Integrate the pinned upstream engine from Elaris. Leave vendor sources untouched and document any necessary minimal patches.
- Prefer the current checkout. If a worktree is necessary, reuse the main Ladybird build where possible.

## Opening pull requests

- Follow the [pull request volume and AI-assisted work guidelines](CONTRIBUTING.md#pull-request-volume-and-ai-assisted-work). Open a PR only when asked, and only for a change you can explain and have checked.
- Check for existing issues and PRs before opening one. Do not open duplicates, split one fix into many PRs, or automatically open a PR for every finding.
- If you are acting for an external contributor, or cannot verify that the requester is a maintainer with write access to the upstream repository, open at most one focused PR at a time. Wait for maintainer feedback and agree on a plan before opening more. Write access to a fork does not count.
- Even when working for a maintainer, open a batch only if they explicitly ask for it. Otherwise, summarize additional findings rather than publishing them as PRs.

## Acceptance and delivery

Verify the requested outcome directly. For a bug, reproduce it and check the same case after the fix. Apply every relevant row below. See [the contributor checks](CONTRIBUTING.md#check-your-change) for commands and platform coverage.

| Change | Evidence |
| --- | --- |
| Documentation or prompts only | Review the diff, validate references and check the instructions against a representative task. |
| Code | Run `./elaris check` and exercise changed behavior on macOS and Linux where available. |
| Visible UI | Inspect the affected states in the app or gallery and compare captures when useful. |
| Ladybird bridge | Follow the [bridge test guide](bridge/README.md) and check the UI-only build. |
| Cargo manifests | Use TOML 1.0 dependency subtables or single-line inline tables. Run `cargo metadata --locked --no-deps --format-version 1`. |

Commit task changes in logical groups using Conventional Commits (`feat` for features, `fix` for fixes, `!` or a `BREAKING CHANGE:` footer for breaking changes). Report the result, checks run and any untested platforms or remaining blockers.
