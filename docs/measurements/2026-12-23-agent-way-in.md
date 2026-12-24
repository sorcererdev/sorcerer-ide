# The agent's way in, 2026-12-23

One measurement, as section 8 of [the spec](../superpowers/specs/2026-12-23-agent-way-in-design.md)
asks: the time of one `read_node` call through the bridge, from the line written to the line
read.

- **Machine:** Apple M5 Pro, 64 GB, macOS 27.0.1 (build 26A434).
- **Build:** `cargo build --release`.
- **Setup:** `sorcerer-ide serve` running on a clone of this repository, and one
  `sorcerer-ide tools` process connected to it as one session (`initialize`, then
  `notifications/initialized`). The file had been read once before the timing started.
- **The run:** 200 calls of `read_node` for `src/platform/adapters/fixed_clock.rs`, node
  `106@5613ed51.76887934`, sent one at a time on the same connection. Each is timed on its own
  from the moment its line is written to the bridge's input to the moment the reply line is read
  from its output, by a throwaway script. Every reply was a success.

| p50 | p90 | p99 | fastest | slowest |
|---|---|---|---|---|
| 0.10 ms | 0.14 ms | 0.31 ms | 0.095 ms | 0.39 ms |

This is the cost of a call once the bridge is running: two socket hops and the core's work. It
leaves out starting the bridge, which Claude Code does once per session. No budget was set for
this step, so nothing here passes or fails.
