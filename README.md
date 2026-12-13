# Injekt Admin

Native GPUI desktop administration for the Injekt2 1.1.0 embedded key-value engine. The interface is inspired by pgAdmin but does not pretend that Injekt is a relational database.

## Installation

```sh
cargo install injekt-admin --version 0.5.0 --locked
injekt-admin
```

Or clone the repository and run `cargo run --locked`. This release was developed and verified locally.

## Workspaces and databases

Open or create local .dat and .inj3 databases. Use + Typed to create an INJ3 file. The File menu saves and reopens explicit JSON workspace files (new destinations only); they store paths, collection definitions, active tab and selected preferences, not key-value data. The data tab supports contains, exact, prefix, suffix and regex searches. Values are hidden by default. Auto-refresh polls file metadata every two seconds when enabled.

## Administration

- Backup/export to a new native snapshot, JSON array of string pairs, CSV with key,value header, or TXT (JSON Lines string pairs).
- Restore into a new DAT database; import into a replacement transaction draft for review before committing.
- Compare two independently read committed snapshots; counts plus the first 500 changed keys.
- Stage commands against an exact snapshot and commit atomically. Conflicts are rejected; undo and redo are available for transaction-editor commits, up to 20 revisions. A revision retains full snapshots in memory for conflict checking.
- Native integrity inspection reports format, exact snapshot/journal/valid/torn-tail bytes, record count, distinct keys and payload; confirmed recoverable-tail repair and checkpoint.
- Isolated temporary-database benchmark: batch write throughput, cold open, update and checkpoint latency. No RSS measurement. Expensive exports, restores, comparisons, integrity checks, checkpoints and benchmarks in Administration run on worker threads; ordinary edits, imports, refresh and transaction commits still run synchronously.

### Command language

Start a draft. Enter one command per line. SET and RENAME separate their two arguments with a literal tab.

```
SET theme	dark
RENAME theme	ui_theme
GET ui_theme
FIND ui_
DELETE_PREFIX cache:
```

GET reports size instead of exposing values. Stage commands, review changed keys, then explicitly commit. DELETE and DELETE_PREFIX remove staged keys only until commit. No SQL.

## Data Collections

Build named Blob views using ordered source databases or contiguous row ranges. Drag sources into the drop zone or use buttons. Collection Groups construct real BlobCollection objects. The dependency explorer lists referenced paths/ranges; copy equivalent Rust source for a single collection. Definitions persist via workspace save/load, but source rows are borrowed on demand from cached databases. Positional ranges may change membership on refresh. No values are copied into workspace files.

## Injekt2 1.0 engine tools

Open read-only from the toolbar, or toggle session access in Administration >
Engine 1.0. Read-only databases use the new read-only engine API for their cached
display, and all GUI mutation paths reject writes while read-only. Explicit
workspace files retain access mode and engine settings; old workspaces still load.

- Edit and validate per-database JSON settings for lock timeout, automatic
  checkpoints, and every engine resource limit. Load the current database's
  settings before editing.
- Run case-sensitive prefix, half-open lexical range, exact and all-entry
  streaming queries, returning a count and up to 100 keys with value sizes.
- Store explicit hexadecimal binary values after confirmation, inspect decoded
  size without revealing contents, and export decoded bytes to a new file.
- Commit JSON batches (insert, put, remove, clear) atomically after confirmation.
  The original exact-snapshot transaction editor and undo/redo remain available.
- Use native 1.0 backup/restore for DAT files, including ordered duplicate keys.
  Existing CSV, TXT, JSON and legacy DAT exchange tools remain available.
- Maintenance and Administration > Integrity / storage provide full integrity
  reports, confirmed tail repair, and native checkpoints.

The cached data editor, comparison and transaction revisions use the configured Database API with exact conflict checks. Resource limits and lock acquisition timeouts cover these database operations. Read-only mode
applies to GUI writes, not other applications; coordinated access still requires
the lock sidecar. The normal cached grid still loads live values in memory.
Streaming queries avoid a separate full-value buffer. INJ2 retains its explicit hex encoding. INJ3 stores raw binary values with an explicit type marker. Engine
resource limits are logical sizes, not a hard RAM cap. Native batch operations
do not enter the legacy transaction undo history.

## Native typed databases (INJ3)

Use Open to load a typed database by its header, or + Typed to create one.
Typed databases appear in the same object explorer, dashboard, Data,
Properties, Visualization, Activity, Maintenance, Data Collections and
Administration tabs. The grid identifies text or binary values and their
actual byte lengths. Binary previews are bounded and hidden by default;
use hex input in the editor to insert, update or delete typed values.
Typed edits reject duplicate-key ambiguity and stale values. Text and raw
binary remain distinct even when a string resembles the legacy encoding.
The visualization measures actual stored payload lengths.

Mixed collection definitions borrow text slices and typed slices without
converting native binary values into strings. Text-only collections still
use Injekt2 Blob and BlobCollection. Mixed collections use an application
level enum of borrowed slices, retain source order/ranges, support first-key
lookup and generate equivalent Rust code. Workspaces store definitions,
paths and settings only, not binary payloads.

INJ3 Administration and Maintenance provide access settings, validated
inspection, backup, refresh and raw binary export. INJ3 is snapshot-only;
journal recovery, the INJ2 text transaction console, its undo/redo history,
and INJ2 CSV/TXT exchange do not operate on typed databases. Use the typed
grid for updates. Existing INJ2 tools remain available for text databases.

## Rendering and tests

GPUI pre-release 0.3.16 and gpui-component 0.13.0 replace the older dependency
chain that included proc-macro-error2. Single-line inputs and text areas
retain their respective editing modes. The main open/create dialogs use
GPUI native platform prompts; tests can drive their simulated responses.

## Reliability and limitations

Backups are consistent logical snapshots rather than byte-identical journals. Integrity checks use the 1.0 engine API. Complete corruption is reported, not silently repaired. The report does not expose each individual frame checksum. Use only local filesystems and cooperating Injekt2 processes. Keep backups before upgrading older files. No encryption, remote servers, SQL, persistent audit trail or cross-database transactions. This is an early release; automated tests exercise core database operations, borrowed views and transfer/conflict behavior. GUI flows and large workloads require further testing.

## License

MIT
