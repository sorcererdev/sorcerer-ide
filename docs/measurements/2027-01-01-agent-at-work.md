# What a key costs while an agent works in sight, 2027-01-01

While an agent works, a light goes over the header of what it was asked, so the window is painted at each frame of the
display. This is what a key takes then, and what it takes with nobody at work.

- **Machine:** Apple M5 Pro, 64 GB, macOS 27.0.1, a display of 60 Hz.
- **Build:** release, at the commit that has the light and the clock.
- **The core:** the built program, serving a scratch repository in the system's temporary folder, with `SORCERER_HISTORIES`
  set to a folder there.

The command is that of [2026-12-27](2026-12-27-window-typing.md): 500 timed keys a run in `fixed_clock.rs`, over the socket,
with the notes beside the code. Two runs each, in turn. In the runs with an agent the keys to the place begin with a question
about the code: `space q w h y enter 3 6 shift-g shift-a`. A script in the place of the program `claude` takes it, calls a tool
once in a second and never ends. No model was called.

**The window was visible and the active one** for each of the 2,000 keys, and each key was in the first paint after it. Each
entry is p50 / p90 / p99 / greatest, in milliseconds.

| | Alone, run 1 | Alone, run 2 | With an agent, run 1 | With an agent, run 2 |
|---|---|---|---|---|
| To the end of the paint | 9.78 / 16.18 / 16.67 / 16.90 | 9.65 / 16.26 / 16.69 / 16.99 | 9.67 / 16.28 / 16.74 / 17.07 | 9.70 / 16.37 / 16.80 / 17.11 |
| The window's thread held | 1.21 / 1.38 / 1.88 / 2.41 | 1.20 / 1.37 / 1.46 / 1.81 | 1.21 / 1.38 / 2.27 / 2.40 | 1.20 / 1.37 / 2.27 / 2.44 |

- **The light costs a key nothing that is felt.** The median differs by 0.1 ms at most. The limit was 1 ms.
- **The light was painted.** With an agent the program counted a frame every 16.67 ms before the first key. Alone it counted
  none, as a window at rest asks for no frame.

Not measured: the energy that a paint at each frame takes, and a display of 120 Hz.
