# What a key costs in the window, 2026-12-27

From a key pressed in the window to the end of the paint that shows it, over the socket, alone and with
an agent that changes the same file ten times a second.

**The measurement of a visible window is still to be made.** These runs were made at night with the display
asleep and the screen locked. macOS gives such a window no frames, and it was never the active one: for each
of the 9,000 keys below the program wrote "not active, NOT visible". So the numbers here leave out what a
person waits for most, the next frame of the display. They are the work alone: the key, the core's reply,
the new layout and the paint, one after the other. They must not be read as the time a person waits, nor be
compared with those of [the missed frame](2026-12-26-missed-frame.md). No budget for the whole way of a key
can be set from them. The command for the missing run is at the end, and it takes about two minutes.

- **Machine:** Apple M5 Pro, 64 GB, macOS 27.0.1, with a display of 60 Hz, asleep. The load was 3 to 4 on
  18 cores, from other programs.
- **Build:** release (`cargo build --release --workspace`), at the commit that adds this file.
- **The core:** the built program, serving a scratch repository in the system's temporary folder, on a
  socket of its own.

## How

The window has a hidden argument, `--measure-typing`. It runs only in a repository in the system's temporary
folder. It opens the usual window on one file, goes to a line in the middle, and types `x` in a comment
there: 30 keys that are not timed and then 500 that are, on a new line after every 60. A key takes GPUI's way
from the event on: the listener, the text given back to the input handler, the view, the socket, and the wait
of 4 ms at most for the reply. What comes before that, from the keyboard to the program, is not in it.

- **A visible window:** it first measures the gap between 60 real frames. Each key is pressed at a random
  moment of that gap after a frame, and timed to the end of the element's paint in the first frame that has
  its letter.
- **A window that is not visible** gets no frames. The measurement then has it painted at once after the key,
  and once more each millisecond until the letter is there. This is what the runs below did.
- For each key it prints the time, how long the window's own thread was held, how many paints it took, and
  whether the window was active and visible. The summary keeps the states apart.

The agent is a session of its own on `sorcerer-ide tools`, as Claude Code is. It replaces one node above the
typed line every 100 ms.

| File | Size | Typed below line | The agent's node |
|---|---|---|---|
| `src/platform/adapters/fixed_clock.rs` | 1,046 bytes, 38 lines | 36 | the function `at` |
| `src/kernel/kept.rs`, the longest of `src/` | 47,021 bytes, 1,238 lines | 643 | a function |
| `view/tests/neovim/cases.toml`, the longest that is written by hand | 111,268 bytes, 5,839 lines | 2,920 | a pair |

## The work of a key, in a hidden window

Three runs of 500 keys, each as p50 / p90 / p99 / greatest, in milliseconds.

| Row | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| `fixed_clock.rs`, alone | 0.73 / 1.06 / 1.71 / 1.79 | 0.94 / 1.09 / 1.71 / 2.22 | 0.92 / 1.13 / 1.54 / 2.26 |
| `fixed_clock.rs`, with the agent | 0.76 / 1.16 / 2.54 / 5.84 | 0.93 / 1.11 / 1.56 / 7.90 | 0.94 / 1.13 / 1.70 / 2.18 |
| `kept.rs`, alone | 3.99 / 4.79 / 5.31 / 5.70 | 3.96 / 4.27 / 5.02 / 5.51 | 4.19 / 4.84 / 5.08 / 5.27 |
| `kept.rs`, with the agent | 4.18 / 4.64 / 7.75 / 9.41 | 4.24 / 4.71 / 8.59 / 9.52 | 4.22 / 4.67 / 8.30 / 9.59 |
| `cases.toml`, alone | 9.23 / 9.73 / 10.25 / 10.61 | 9.07 / 9.46 / 9.93 / 12.57 | 9.08 / 9.53 / 9.79 / 10.17 |
| `cases.toml`, with the agent | 9.07 / 14.83 / 23.40 / 24.36 | 9.02 / 15.88 / 21.53 / 27.73 | 8.91 / 13.63 / 21.00 / 23.35 |

Of that, the window's own thread was held by the key itself, p50 / p99 / greatest, the worst of the three runs
for each: 0.73 / 1.39 / 1.98 ms in `fixed_clock.rs` alone, 4.06 / 5.16 / 5.52 ms in `kept.rs`, and 9.14 / 10.16 /
12.44 ms in `cases.toml`. The rest, 0.1 to 0.2 ms, is mostly the paint.

Keys whose text was in the first paint:

| File | Alone | With the agent |
|---|---|---|
| `fixed_clock.rs` | 1,500 of 1,500 | 1,498 of 1,500 |
| `kept.rs` | 1,500 of 1,500 | 1,493 of 1,500 |
| `cases.toml` | 1,500 of 1,500 | 1,333 of 1,500 (89 %) |

That paint came at once. In a visible window the reply has the rest of the frame's gap as well, so more may
be in the first frame. That is to be seen.

- **In a file of ordinary length a key is about 1 ms of work,** and an agent changes little.
- **The window's work grows with the file, and is most of a key.** The core answers a key in 0.06 ms in
  `fixed_clock.rs` and 0.16 ms in `kept.rs` ([measured the day before](2026-12-26-typed-edit.md)), against
  0.7 to 0.9 and 4.0 to 4.2 ms here. The colours of a block are worked out for the whole block at each
  version, which is the likely reason. It was not looked into.
- **In 5,839 lines a key takes 9 ms, more than half of a frame at 60 Hz.** With an agent in the same file one
  key in ten was not in the first paint, and the slowest took 28 ms. The limit of 4 ms is on the wait for the
  reply: a message that has come is taken in to its end, and in that file that alone can take longer.

A fourth run, made to try the command below, had the same p50 and p99 within a tenth, or lower ones. But a few
single keys were slower than any in the table: 4.1 ms in `fixed_clock.rs`, 18.3 ms in `kept.rs` and 17.6 ms in
`cases.toml`, all alone, and 3 of those 1,500 keys were not in the first paint. A trial before the three runs
had one of 9.2 ms in `fixed_clock.rs` too. Nothing in the runs says why.

## Budgets

For the work alone, as for the kernel and the core: the worst p99 of the three runs times three, rounded up to
two significant figures. Nothing fails over them yet; they are what a later run is compared with.

| File | Worst p99, alone | Budget | Worst p99, with the agent | Budget |
|---|---|---|---|---|
| `fixed_clock.rs` | 1.71 ms | 5.2 ms | 2.54 ms | 7.7 ms |
| `kept.rs` | 5.31 ms | 16 ms | 8.59 ms | 26 ms |
| `cases.toml` | 10.25 ms | 31 ms | 23.40 ms | 71 ms |

The budget for a key to the end of paint in a visible window is **not set**. It comes from the run below.

## The command

On the screen that is to be measured, awake and unlocked, from the repository's root. The window opens six
times, for some 20 seconds each. **Leave it in front and touch nothing.** A run prints "a frame every" and the
gap first when the window is visible, and "no frame came" when it is not. The path of a visible window has not
been run yet.

First the agent, in a file `agent.py` in a folder outside the repository:

```python
import json, subprocess, sys, time
core, file, kind, first, last = sys.argv[1:6]
tools = subprocess.Popen([core, "tools"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

def ask(method, params):
    tools.stdin.write(json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}) + "\n")
    tools.stdin.flush()
    return json.loads(tools.stdout.readline())["result"]

def call(name, **arguments):
    return ask("tools/call", {"name": name, "arguments": {"file": file, **arguments}})["content"][0]["text"]

ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "agent", "version": "1"}})
node = call("nodes", kind=kind, lines=[int(first), int(last)]).split()[0]
text = call("read_node", node=node).split("\n", 1)[1]
made, start = 0, time.monotonic()
try:
    while True:
        number = f"/* {made} */" if kind == "function_item" else str(made)
        said = call("replace_node", node=node, text=text[:-1] + number + text[-1])
        node = said.split("The node is now ")[1].split()[0]
        made += 1
        time.sleep(max(0, start + 0.1 * made - time.monotonic()))
except (BrokenPipeError, IndexError, ValueError):  # the core has ended
    print(made, "changes by the agent")
```

Then, with the path of that file in the first line:

```sh
agent=/the/folder/of/agent.py
cargo build --release --workspace
cat > "$(dirname "$agent")/measure.sh" <<'END'
# <file> <kind> <first line> <last line> <keys to the place> <keys to the next line> <alone or agent> <agent.py>
program=$PWD/target/release scratch=$(mktemp -d)
export XDG_RUNTIME_DIR=$scratch/x
mkdir -m 700 "$scratch/x"
mkdir -p "$scratch/r/$(dirname "$1")"
cp "$1" "$scratch/r/$1"
cd "$scratch/r" && git init -q
"$program/sorcerer-ide" serve > "$scratch/core" & core=$!
until grep -q serving "$scratch/core"; do sleep 0.1; done
"$program/sorcerer-ide-window" --measure-typing "$1" "$5" "$6" > "$scratch/keys" & window=$!
sleep 1
[ "$7" = agent ] && { python3 -I "$8" "$program/sorcerer-ide" "$1" "$2" "$3" "$4" & }
wait $window
kill $core
wait
echo "== $1, $7"; head -1 "$scratch/keys"; grep -A 3 '^[0-9]* keys' "$scratch/keys"
rm -rf "$scratch"
END
for with in alone agent; do
  sh "$(dirname "$agent")/measure.sh" src/platform/adapters/fixed_clock.rs function_item 20 34 '3 6 shift-g o / / space' 'enter / / space' $with "$agent"
  sh "$(dirname "$agent")/measure.sh" src/kernel/kept.rs function_item 130 200 '6 4 3 shift-g o / / space' 'enter / / space' $with "$agent"
  sh "$(dirname "$agent")/measure.sh" view/tests/neovim/cases.toml pair 20 40 '2 9 2 0 shift-g o # space' 'enter # space' $with "$agent"
done
```

The keys are those of the built-in mapping. A mapping of your own is not read for this.

## Not measured

- A window that is visible or active, and so the whole way of a key as a person has it.
- What an input method, a held key or a paste costs.
- Displays faster than 60 Hz, Low Power Mode, other machines.
