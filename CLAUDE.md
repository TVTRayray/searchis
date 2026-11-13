# Searchis agent workflow

- Target: Arch Linux + KDE Plasma 6 **Wayland**; runtime Rust + gpui-kit (PRD v0.5). Code lives in the root Cargo workspace `crates/` (`searchis-core`, `searchis-platform`, `searchis-app`). During change `phase11-gpui-wayland`, `src/` (React) and `src-tauri/` are reference-only.
- For Rust logic, run the smallest relevant `cargo test -p <crate> <filter>` first, then `cargo test --workspace`. While `src-tauri/` exists it must keep passing `cd src-tauri && cargo test`.
- System-integration acceptance runs only in a private D-Bus + nested headless `kwin_wayland --virtual` with its own `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and Wayland socket (`tools/acceptance/`; patterns in `spike/gpui-wayland/run-*.sh`). Never run it against the real session.
- Do not automate the KDE global shortcut, clipboard writes, auto-paste, or real foreground-window input in the real session unless explicitly requested.

## SpecFlow workflow

- Project rules live in `.agent/AGENT.md` (constitution); workflow state lives in `.specflow/` — a change's `state.yaml` is authoritative, not chat or `.agent/master_plan.md` (Phase 1–9 archive only).
- Only do the role and target spec named in your task package `.specflow/changes/<change>/handoffs/<task-id>.yaml`; read its inputs plus the matching `contracts/NN-*.md`.
- Only modify files in the task's `allowed_paths`; "仅限" limits in the contract also apply.
- Never mark QA passed, approve, or archive yourself; write `handoffs/<task-id>.result.yaml` (Reviewer also fills `reviews/<task-id>.md`) and let the runtime advance state.
- Subagents are forbidden unless the task package is a read-only subagent task dispatched by the orchestrator.
- On ambiguous requirements, architecture/security risk, out-of-scope edits, or blockers: write `outcome: needs_decision` (or `blocked`) in the result and stop.
- On-device checks (KDE shortcut, real clipboard, auto-paste into real apps, tray, real fcitx5 input, device screenshots) are marked `pending_human` in QA, never automated without explicit approval.
- CLI: `.spec-workflow/bin/specflow <command>` from the repo root (vendored, read-only runtime committed with the project; never edit `.spec-workflow/` or use another SpecFlow checkout).
