# Injekt Admin

Native desktop administration for the Injekt2 0.8.0 embedded key-value engine. The interface is inspired by pgAdmin but does not pretend that Injekt is a relational database.

## Installation

```sh
cargo install injekt-admin --version 0.2.0 --locked
injekt-admin
```

Or clone the repository and run `cargo run --locked`. This release was developed for and tested on Windows. Other platforms have not been verified.

## Workspaces and databases

Open or create local .dat databases. The File menu saves and reopens explicit JSON workspace files (new destinations only); they store paths, collection definitions, active tab and selected preferences, not key-value data. The data tab supports contains, exact, prefix, suffix and regex searches. Values are hidden by default. Auto-refresh polls file metadata every two seconds when enabled.

## Administration

- Backup/export to a new native snapshot, JSON array of string pairs, CSV with key,value header, or TXT (JSON Lines string pairs).
- Restore into a new DAT database; import into a replacement transaction draft for review before committing.
- Compare two independently read committed snapshots; counts plus the first 500 changed keys.
- Stage commands against an exact snapshot and commit atomically. Conflicts are rejected; undo and redo are available for transaction-editor commits, up to 20 revisions. A revision retains full snapshots in memory for conflict checking.
- Cold-open engine integrity verification and storage payload/residual estimate; checkpoint and compare file sizes.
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

## Reliability and limitations

Backups are consistent logical snapshots rather than byte-identical journals. Integrity check uses the public library API; exact journal offsets, frame checksums and recoverable incomplete-tail details are not exposed. Storage residual is an estimate. Use only local filesystems and cooperating Injekt2 processes. Keep backups before upgrading older files. No encryption, remote servers, SQL, persistent audit trail or cross-database transactions. This is an early release; automated tests exercise core database operations, borrowed views and transfer/conflict behavior. GUI flows and large workloads require further testing.

## License

MIT
