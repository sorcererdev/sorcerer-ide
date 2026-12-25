# The missing edits, part 3, 2026-12-25

Three measurements on a Markdown file, as section 7 of
[the spec](../superpowers/specs/2026-12-24-missing-edits-design.md) asks: the time of one
`nodes`, `insert_node` and `delete_node` call through the bridge, from the line written to the
line read. The method is that of [part 1 and 2's measurement](2026-12-24-missing-edits.md).

- **Machine:** Apple M5 Pro, 64 GB, macOS 27.0.1 (build 26A434).
- **Build:** `cargo build --release`, from the tree of the commit that holds this page.
- **Setup:** `sorcerer-ide serve` running on a clone of this repository, and one
  `sorcerer-ide tools` process connected to it as one session. The clone has its own socket
  folder.
- **The file:** `docs/architecture.md`, 422 lines, 256 nodes (14 sections, 76 paragraphs, 57 list
  items and their markers, 14 headings, 10 lists, 3 code blocks). It was opened by a `nodes` call
  before the timing started.
- **The runs:** 100 calls each, one at a time on the same connection, each timed on its own by a
  throwaway script. Three runs for each tool.
  - `nodes`: the whole file, with no filter.
  - `insert_node`: the text `marker line` after the section `## Between features`
    (`70@847e16c1.7b9d835d`, lines 135 to 172), by the id first read. Every reply was a success:
    the one id served all 100 calls. The edits were discarded between runs.
  - `delete_node`: before each call an `insert_node` (not timed) put `marker line` after the same
    section, and the call deleted the paragraph that insert reported, by its new id.

| call | run | p50 | p90 | p99 | fastest | slowest |
|---|---|---|---|---|---|---|
| `nodes` | 1 | 3.26 ms | 3.41 ms | 3.59 ms | 3.16 ms | 3.59 ms |
| `nodes` | 2 | 3.26 ms | 3.37 ms | 3.54 ms | 3.15 ms | 3.54 ms |
| `nodes` | 3 | 3.33 ms | 3.53 ms | 3.86 ms | 3.15 ms | 3.86 ms |
| `insert_node` | 1 | 3.36 ms | 3.47 ms | 6.65 ms | 3.18 ms | 6.65 ms |
| `insert_node` | 2 | 3.47 ms | 3.69 ms | 3.81 ms | 3.18 ms | 3.81 ms |
| `insert_node` | 3 | 3.33 ms | 3.49 ms | 3.58 ms | 3.16 ms | 3.58 ms |
| `delete_node` | 1 | 3.21 ms | 3.37 ms | 3.57 ms | 3.10 ms | 3.57 ms |
| `delete_node` | 2 | 3.21 ms | 3.35 ms | 3.41 ms | 3.11 ms | 3.41 ms |
| `delete_node` | 3 | 3.28 ms | 3.42 ms | 3.57 ms | 3.12 ms | 3.57 ms |

The p99 of `insert_node` run 1 (6.65 ms) is one slow call in a hundred.

**The size of the reply.** With no filter, `nodes` gives a count when a file has more than 200
nodes, so the call above answered with 253 bytes:

```
256 nodes. Narrow by kind or by lines. 76 paragraph, 57 list_item, 57 list_marker_minus, 14 atx_heading, 14 section, ...
```

The whole list, from `sorcerer-ide nodes docs/architecture.md` at the command line (which has no
limit), is 256 lines and 27,166 bytes. `nodes` with the kind `section` gives 14 lines and 1,014
bytes.

The three calls cost about the same, and about what an insert on a Rust file of 1,172 lines and
6,320 nodes cost in part 1 (p50 3.14 ms). The time was not split further. No budget was set, so
nothing here passes or fails.
