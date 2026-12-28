# Broken files: report, 2026-12-28

A file that typed edits broke no longer shuts an agent out. It is one node: an agent can list it, read it,
replace it whole and delete it, as it could a file that did not parse when it was opened. A person who is still
typing is not written over by a text read before their last key, since a replace names the text that was read.
The design is
[section 5, "Broken files"](../superpowers/specs/2026-12-27-disk-keys-broken-files-design.md), and the plan is
[part C of the plan for that design](../superpowers/plans/2026-12-27-disk-keys-broken-files.md).

**Nobody has done the hand run yet.** All was run on macOS only.

## What changed

Before, every command on the nodes of such a file was refused as `not_parsing` with "Try again shortly", for as
long as the person left it broken. Now:

| What an agent asks of a file typed broken | What happens |
|---|---|
| `nodes` | One node, the file's own, below a line that says the file does not parse, who typed last and that they may still be typing. |
| `read_node` on that node | The whole text as it is now, also when the id was read before the last key. |
| `replace_node` on that node | The new text takes its place, whether it parses or not. |
| `delete_file` with the id of that node | The file goes. |
| `replace_node` or `delete_file` with an id from before the last key | Refused as changed since it was read. Nothing is lost. |
| `insert_node`, `delete_node`, and the whole lines of a node (which adding a block asks for) | Refused as `not_parsing`, also for the file's own node: there is no node inside to name. |
| A read or a replace of a node inside | Refused as `not_parsing`. `delete_file` says instead that the node is inside the file. |

The refusal as `not_parsing` now says what to do: the file does not parse, who changed it last, and "Somebody
may still be typing. Try again shortly; if it stays broken, read the file as one node (ask nodes for the kind
file) and replace it whole." The wire name is the same. `nodes` says above the one line that the file does not
parse, who changed it last, and "Somebody may still be typing. Until it parses, the file is one node." It says
nothing of the kind of a file that was opened broken.

A replacement that parses gives the file its nodes again. A call that is refused, or that only reads, changes
nothing: what was typed still waits, and once the text parses, ids read before the break are followed as before.

[The architecture document](../architecture.md) and
[the window design](../superpowers/specs/2026-12-25-window-design.md), section 5.2 and its call 3, now say this.

## To know or decide

1. **After an agent's mend, `u` may break the file again.** When the agent took the typed bytes out, or changed
   them, `u` is refused once, as changed by the agent, and then passed over. When the agent mended **beside** them,
   as by adding `)` after the person's `(`, the `(` is still the person's own: `u` takes out only that, and the
   file does not parse again. This is the rule that undo already had for text typed beside another's change. It is
   left as it is. *To change it:* the undo rule would have to refuse here too.
2. **A replace starts the file afresh.** The ids read before the break are not followed past it. If the new text
   is broken too, the file is as one opened broken: it has one node, and an id of a node inside names nothing.

## Known limits

- **Undo after a mend beside the typed bytes** takes only those out and breaks the file again (item 1 above).
- **`delete_file` parses a broken file once under the command lock**, so a key typed just then waits for that
  parse. It did so before this work too, and then only to refuse.
- **A block of a stretch of a broken file cannot be added.** That stays refused until part 4 of the window design
  decides it.
- **No time limit holds an agent back** while a person types. What protects the person is that a replace is
  refused when the file changed since it was read. An agent that reads and replaces between two keys does replace
  the half typed text.
- **`read_node` does not say that a file is broken by typing**, nor who typed last. `nodes` and the refusal of
  a node inside it do. So an agent that reads the file's own node with an id it already had, between `(` and `)`,
  gets the text and no reason.
- **`nodes` says nothing of a file that was broken before anybody typed in it**: one opened broken, or one
  replaced by text that is still broken. That holds also when a person then types on in it, though they may be
  typing just then. A replace is still refused when the file changed since it was read.

## Hand run

**Not done yet.** It needs this branch's core and window installed and serving. In the repository's folder:

```sh
sorcerer-ide stop              # save or discard first what is unsaved
cargo install --path .
cargo install --path window
sorcerer-ide serve             # stays in this terminal
```

In a second terminal: `sorcerer-ide-window src/platform/adapters/fixed_clock.rs`. In a third, start an agent in
the repository's folder, or reconnect its tools (`/mcp`). Begin with nothing unsaved and `git status` clean. The
steps are done in order. `i` starts typing and `escape` ends it.

| | Do | Expect | Seen |
|---|---|---|---|
| 1 | In the window, on the line `self.time`, `A`, type `(`, `escape` | The `(` is shown after `self.time`; the file does not parse now | |
| 2 | Ask the agent to list the nodes of the file, and to read the one it gets | A line saying that the file does not parse, that the person changed it last, that somebody may still be typing and that until it parses the file is one node; below it one node, of kind `file`. Its text is the file's, with the `(` | |
| 3 | Ask the agent to add a comment with `insert_node`, after the file's own node | Refused; the text says who changed the file last, that they may still be typing, to try again shortly, and if it stays broken to read and replace it whole. Nothing changes | |
| 4 | Ask the agent to read the file again, to wait for your word, and then to replace it whole without the `(`. Before you give the word, type a second `(` in the window | The replace is refused as changed, with the text as it is now. Both `(` stay | |
| 5 | Ask the agent to go on: replace the file whole, without either `(` | The window shows the mended text | |
| 6 | Ask the agent to list the nodes again | All the nodes are back | |
| 7 | In the window, `u` | Refused, as the agent changed the file where the `(` was typed; the text stays. No crash | |
| 8 | Type `(` at the same place again, `escape`; ask the agent to mend it by adding `)` beside it; then `u` | The mend parses. `u` takes out the `(` alone, and the file is broken again: the known limit | |
| 9 | Ask the agent to delete the file, which is broken now | The file is gone from the disk; the block says `lost` and keeps its text | |

At the end, `:q`, then `git checkout -- src/platform/adapters/fixed_clock.rs` and `sorcerer-ide stop`.
