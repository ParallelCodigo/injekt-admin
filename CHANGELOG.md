# Changelog

## 0.5.0 - 2026-12-13

- Migrate to GPUI pre 0.3.16 and gpui-component 0.13.0; use the platform backend and separate multiline fields. Remove the old proc-macro-error2 dependency chain.
- Integrate INJ3 into the explorer, grid, visualization, workspace and mixed borrowed collections. Keep actual binary values typed and preserve text-only Blob behavior.
- Use GPUI native open/save prompts, add simulated interaction coverage and a native Windows UI Automation smoke script. Preserve the established layout.

## 0.4.0 — 2026-12-13

- Upgrade to Injekt2 1.1.0. All cached editor transactions and undo/redo use the configured engine, retaining conflict checks, read-only enforcement, resource limits and lock timeouts.
- Native INJ3 typed-file creation, copy migration, inspection, raw binary write/export and backup tools. INJ2 remains unchanged.
- Add configured editor limit/timeout tests, typed inspection tests and GPUI simulated interaction coverage of all eight tabs, insert/commit, read-only rejection and settings loading. All 17 tests pass. Native dialogs and drag/drop remain separate verification work.

## 0.3.0 — 2026-12-13

- Upgrade to Injekt2 1.0.0; preserve the existing pgAdmin-inspired layout and tools in the native GPUI implementation.
- Add read-only opening, workspace-persisted per-database engine settings, logical resource limits, automatic checkpoint configuration and lock acquisition timeout controls.
- Add native integrity statistics, confirmed incomplete-tail recovery, and checkpoint measurement.
- Route native DAT backup and restore through the 1.0 API, retaining duplicate-key order and non-overwriting destinations.
- Add streaming query previews, explicit binary value input and decoded export, and native atomic JSON batches.
- Preserve the original conflict-checked editor, transaction draft/undo/redo, visualization, collection and workspace tools. Native batches do not enter legacy undo history.
- Add five engine regression tests; 14 automated tests pass and the application starts successfully. Full interactive GUI verification remains outstanding.

## 0.2.0

- Original administration, transaction editor, collections, workspace, monitoring, comparison and maintenance tools.
