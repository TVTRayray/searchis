# .spec-workflow

Vendored SpecFlow runtime. **Do not edit files here**: `MANIFEST.sha256` records every file, and an upgrade refuses to overwrite local edits.

- Run: `.spec-workflow/bin/specflow <command>` from the project root (`help` lists commands, `version` shows what is installed).
- Project data and settings live in `.specflow/` (config, changes, system specs, `ORCHESTRATOR.md`).
- Project-specific behaviour goes into `.specflow/config.yaml` (for example `hc.prompt_append`, `hc.spec_args`, `execution.implementer_paths`).
- To change the runtime itself, change the kit, then reinstall from the kit: `npm run vendor -- <project-path>`.
- Docs: `docs/01-methodology/` (protocol, state machine, role prompts) and `docs/03-guides/` (orchestrator runbook, configuration).
