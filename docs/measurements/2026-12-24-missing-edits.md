# The missing edits, part 1, 2026-12-24

One measurement, as section 7 of [the spec](../superpowers/specs/2026-12-24-missing-edits-design.md)
asks: the time of one `insert_node` call through the bridge, from the line written to the line
read.

- **Machine:** Apple M5 Pro, 64 GB, macOS 27.0.1 (build 26A434).
- **Build:** `cargo build --release`, at the commit before this one.
- **Setup:** `sorcerer-ide serve` running on a clone of this repository, and one
  `sorcerer-ide tools` process connected to it as one session (`initialize`, then
  `notifications/initialized`).
- **The file:** `src/kernel/kept.rs`, 1,172 lines, 6,320 nodes. It was opened by a `nodes` call
  before the timing started.
- **The run:** 100 calls of `insert_node`, one at a time on the same connection, each putting
  `// marker` after the same function, `sorted_without_repeats` (`3296@cab3f8f2.e8e055bf`, lines
  650 to 658), by the id first read. Each is timed on its own from the moment its line is written
  to the bridge's input to the moment the reply line is read from its output, by a throwaway
  script. Every reply was a success: the id of a node outside each edit is followed exactly, so
  the one id served all 100 calls. The file grew to 1,372 lines. The edits were discarded between
  runs.

Three runs of 100:

| run | p50 | p90 | p99 | fastest | slowest |
|---|---|---|---|---|---|
| 1 | 3.14 ms | 3.38 ms | 3.59 ms | 3.04 ms | 3.59 ms |
| 2 | 3.14 ms | 3.37 ms | 3.76 ms | 3.04 ms | 3.76 ms |
| 3 | 3.16 ms | 3.35 ms | 3.61 ms | 3.04 ms | 3.61 ms |

This is the cost of one insert once the bridge is running: two socket hops, a look at the disk,
the exact edit, a parse of the whole file, and the carrying of every id across the edit. It was
not split further. For comparison, one `read_node` of a file of 36 lines took 0.10 ms at p50 (see
[the agent's way in](2026-12-23-agent-way-in.md)). No budget was set for this step, so nothing here passes or fails.
Part 2 adds `delete_node` to this page.
