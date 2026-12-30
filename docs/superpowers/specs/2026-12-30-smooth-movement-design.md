# Smooth movement in the window

2026-12-30. Status: **accepted.** Issue #47. The design was written before the review panel, the lists behind the
prompt and the tasks of agents were there. Section 8 says what the code since then has changed in it.

## 1. What is seen

- `ctrl-d`, `ctrl-u`, the wheel and a motion that leaves the window: the text slides to its new place. After `G`, or
  `n` to a far match, only the last row of the way is slid, as in Neovide.
- The cursor glides. On a long move its back edge comes later than its front, so it stretches.
- Typing: the letter is there in the first paint, as now. The cursor is behind it for two or three frames.
- An edit, an agent's push, a block that comes or goes, a list that opens: the text is at its new place at once.
- With the setting off, or macOS set to reduce motion: the window as it was before.

## 2. The model

**The window keeps, for each moving thing, how far it is drawn from where it belongs. That distance goes to 0 with
time.** The things are the text (one distance, down) and the four corners of the cursor (each across and down).

- One type, `Away { distance, speed }` in pixels, moved on by a critically damped spring. GPUI has the exact step
  (`SpringConfig::step`, `gpui-0.3.0/src/spring.rs`): it does not depend on the frame rate and keeps the speed.
- A new frame of the view changes where things belong. **What is on the screen does not jump: the distance takes up
  the difference.** Text scrolled by `d` rows gets `d` rows more of distance. There is no "animation" that starts or
  ends, so nothing to interrupt.
- Paint = take up the difference, move on by the time since the last paint, draw. If any distance is left, ask for
  the next frame. Else ask for nothing.
- The cursor belongs to its row *as the text is drawn*, held within the rows of text. So it rides with the text.
- **What was not on the screen has no distance.** It is drawn where it belongs. That is the first paint, a cursor that
  comes back into sight, and the text once a panel over it has closed.

**The view gives one new number, `Frame::scrolled`:** how many rows its window was scrolled in all, down less up.
The window slides by the difference between two frames. It cannot work this out by itself: when an agent
puts 3 lines in above, the rows look just as if a person had scrolled by 3. The view knows, and it stays a plain value.

Counted are `move_the_window` (wheel, half windows) and `show` for a motion. A search or a list of lines that is given
up has the count as it was when it began. Not counted are `lay_out_again`, `keep_in_sight` (the cursor after an edit, a
push or a new list of blocks), `resize_the_window`, `give_up_rows` and `begin_at`: these move the window because the text
or its room changed.

**Rows from outside the frame are those painted before.** The window keeps each painted row (its shaped line and what is
behind it) under its place, `scrolled + row`. A slide draws the places in sight: the frame's rows, and beside them the
kept ones. A place that was never painted is empty. At rest only the frame's rows are kept.

**The first row does not slide.** The view always shows a header there, whatever row is on top. It is drawn in place,
and the text slides beneath it, clipped to the rows between it and the open list or the status row.

## 3. The numbers

| | Neovide's default | Here | Name in `window/src/timings.rs` |
|---|---|---|---|
| Text slides | 0.3 s | 0.3 s | `SLIDE` |
| Cursor, its back corners | 0.150 s | 0.150 s | `GLIDE` |
| Cursor, its front corners | 0 (`trail_size` 1.0) | 0.075 s (a trail of 0.5) | `GLIDE_IN_FRONT` |
| Cursor, up to 2 columns on one row | 0.04 s | 0.04 s | `SHORT_GLIDE`, `COLUMNS_OF_A_SHORT_GLIDE` |
| Far: a screen of rows or more | the last 1 row slides | the same | `ROWS_OF_A_FAR_SLIDE` |
| At rest | 0.01 row, 0.01 pixel | 0.25 pixel, for all | `AT_REST` |
| Longest step of one paint | goes on in steps of 1/120 s | 1/30 s | `LONGEST_STEP` |

Sources, at commit `e91965a`:
[settings](https://github.com/neovide/neovide/blob/e91965a4a9de92a3e95eb776b191ef9cccb071b4/website/docs/configuration.md),
[spring](https://github.com/neovide/neovide/blob/e91965a4a9de92a3e95eb776b191ef9cccb071b4/src/renderer/animation_utils.rs),
[cursor](https://github.com/neovide/neovide/blob/e91965a4a9de92a3e95eb776b191ef9cccb071b4/src/renderer/cursor_renderer/mod.rs),
[scrolling](https://github.com/neovide/neovide/blob/e91965a4a9de92a3e95eb776b191ef9cccb071b4/src/renderer/rendered_window.rs).

- **What a length means:** the spring's rate is `4 / length`, in Neovide and here. Half the way is done after 0.42 of the
  length, and 9 % is left at its end (Neovide's comment says 2 %, its formula gives 9 %). A slide of 10 rows is half
  done after 126 ms and at rest after about 0.67 s; the cursor over one row is at rest after about 0.24 s.
- **Why a trail of 0.5:** the cursor is to stretch a little. The stretch is then about a third of the way at most.
  Neovide's 1.0 puts the front there at once, so the stretch begins as long as the whole move.
- **The longest step** makes the first paint after a rest move on already: the cursor behind a typed letter has 15 % of
  its way left in that paint. A frame that comes late is no leap either.

## 4. What GPUI 0.3.0 gives

- **Next frame:** `Window::request_animation_frame` and `on_next_frame` (`gpui-0.3.0/src/window.rs`). The first tells the
  view on the next frame. With none asked for, nothing more is painted for this.
- **Time:** `cx.background_executor().now()` (`src/executor.rs`). In tests it is a clock moved by hand
  (`advance_clock`), with `Window::simulate_next_frame` for the frame.
- **Reduce motion:** `App::reduce_motion` and `set_reduce_motion` (`src/app.rs`). It starts as `false`, and no GPUI crate
  sets it from macOS. We ask `NSWorkspace::accessibilityDisplayShouldReduceMotion` (`objc2-app-kit` 0.3.2,
  `NSAccessibility.rs`, a safe call), a crate that is in `Cargo.lock` already.
- **Drawing:** `with_content_mask` clips, `PathBuilder` and `paint_path` draw the four corners. Letters stand on whole
  device pixels down the screen (`SUBPIXEL_VARIANTS_Y` is 1), so sliding text stays sharp and moves by whole pixels.

## 5. The hard cases follow from the model

| Case | What happens, and why |
|---|---|
| Edit, push, block added or removed, Enter on the last row | `scrolled` is the same, so the text does not slide. The cursor glides if its place moved |
| Edit or push while the text slides | The new rows stand on their places at once, and the slide goes on. A kept row can be out of date until it has left |
| Second movement during the first, held keys | The distance grows or shrinks by the new rows, and the speed stays. It is held to a screen of rows; more in one step is the far case |
| `ctrl-d` | The text and the cursor's line both go down 10. The cursor runs ahead and comes back with the text, as in Neovide |
| Click or drag while it slides | It lands on what is drawn under the pointer: the text's distance is taken off. On a row that is leaving: the nearest row of the frame |
| Selection, matches, colors, marks to review | They belong to a row and are drawn with it. Kept rows have them as they were painted |
| Composition, the `j` of `j k` | Drawn on the cursor's row, so with the text. The system is told the place of rest for its list of words |
| Prompt opens | The cursor belongs to the status row, which does not slide: it glides there, and back after |
| Lists, menu, question | They have no cursor and do not slide. The question leaves the cursor in the text |
| Panel over the document | No row of the text is on the screen, so the text has no distance, and the panel is drawn in place. When it closes the text is in place too, also where a key of the panel went to a change |
| Cursor off the rows | None is drawn, and its distances are forgotten. It comes back in place |
| First paint, resize, hidden window | Nothing was scrolled, so nothing slides. A hidden window gets no frames, and goes on by one longest step |

**The switch** is one value, `cx.reduce_motion()`: true with the setting off or macOS set so. Every distance is then 0, and
no frame is asked for. It is read at the start and each time the window becomes active.

**The setting** is `movement = "none"` in `sorcerer-ide/window.toml`, beside `keys.toml` (the default is `"smooth"`). It is
the window's first settings file. One with a fault is set aside, with a notice in the status row.

## 6. The plan

Files are changed through the core's tools; `spellbook sync` adds the modules. Each new file of `window/src/` begins with
`#![cfg(target_os = "macos")]`. `Painted` goes on saying where things belong, so the tests of before hold.

1. **The view says how far it has scrolled.** `view/src/shown_document.rs` (`scrolled: i64`, one private method that moves
   the window and counts; `keep_in_sight` beside `show` for the text's changes), `view/src/view/from_core.rs`,
   `view/src/frame.rs`, `view/src/view/the_view.rs`. Tests in `view/tests/scrolled.rs`: `ctrl-d` counts its rows and
   `ctrl-u` takes them back; at the end of the document only the rows really moved count; an edit, a push above the
   cursor, a removed block and an opened list count nothing.
2. **The distances, pure.** `window/src/timings.rs` (section 3, nothing else), `away.rs` (`Away`: `taking_up`,
   `after(elapsed, length)`, `is_at_rest`), `moving.rs` (`Moving`, with the text's `Away` and the cursor's four corners;
   `Homes`, where things belong; `Moving::after(self, Homes, elapsed)`). Tests in `window/tests/moving.rs`, with no
   window and no clock: half the way at 0.42 of a length; two steps of 8 ms are one of 16; nothing on screen jumps when
   homes change; a second scroll adds up; the far case is one row; the cursor stays on a wheel turn at its line; front
   corners lead; everything comes to rest.
3. **The text slides.** `window/src/kept_rows.rs` (`KeptRows`: painted rows by place), `frame_element.rs` (first row in
   place, the text clipped and moved, the next frame asked for), `shaped_rows.rs` (`ShownText` takes the text's
   distance), `listeners.rs`, `document_window.rs`. `Painted` gets `text_away: Pixels`. The test support sets
   `set_reduce_motion(true)`; tests of movement in `window/tests/sliding.rs` unset it, and move the clock by hand: rows on
   both sides are drawn, the header stays, a click lands on the row that is seen, a push does not slide, a panel is in
   place, at rest `simulate_next_frame` runs 0 callbacks.
4. **The cursor glides.** `frame_element.rs`: four corners as a path while they move, the quad of before at rest, under
   the letters as now. `Painted` gets `cursor_corners`. Tests in `window/tests/gliding.rs`: into the prompt and
   back; bar to block; at rest exactly the cursor of before; gone when off the rows.
5. **The switch, and the documents.** `window/src/settings.rs`, `system_motion.rs` (the one call to macOS), `start.rs`;
   `view/src/link/own_files.rs` finds a person's file by name; `window/Cargo.toml` (`toml`, `objc2-app-kit`). Tests: the
   setting's text to a value; off paints as before and asks for no frame. Then `--measure-typing` with it on and off, with
   the numbers in `docs/measurements/`: the letter must be in the first paint as often as before. `CLAUDE.md`,
   `docs/architecture.md` and `.sorcerer/scry.toml` get the rule of section 2.

## 7. To judge by eye (each but the last two is one number in `timings.rs`)

- `ctrl-d` pressed often: is 0.3 s too slow? Try 0.2. With `j` held (30 a second) the cursor is about 2 rows behind,
  and at the window's edge the text about 4.
- The stretch: too little or too much? 0.075 s in front; 0 is Neovide's, 0.150 is none.
- `G` and `n`: is one row enough to feel a slide? Try 3 or 5. Typing fast: is the cursor late? Try 0 for `SHORT_GLIDE`.
- The trackpad: the view takes whole rows, so the text follows the fingers in steps of a row, smoothed, as in Neovide. If
  that feels like rubber, the text should follow the fingers by the pixel: a change to the model, for later.
- The wheel past the cursor: it goes at once while its line is still leaving.

## 8. What the code since then has changed

- **The panel** of the changes to review is drawn in place of the text, and its rows, its own scrolling and the row with
  its cursor do not move smoothly. It needs no case of its own: it is "what was not on the screen has no distance".
- **The far case** is a scroll of as many rows as there are for the text in sight, or more. An open list leaves the text
  fewer. The smaller of the rows before and after counts, as no others were painted.
- **A drag** begins once the pointer is more than 3 pixels from where the button went down. The text slides on under a
  hand that is still, so the line under the pointer does not say that the hand has moved.
- **A short glide** is judged when the cursor's place changes, by what is left of the way: at most 2 columns, on one row.
  So letters typed fast are short glides, and one typed while the cursor still comes from another row is none.
- **The switch** is read in `start.rs` and not in the window's own code, so no test asks the Mac it runs on.
- **The cursor is painted over the ground of an open list**, which it can glide across on its way to the prompt.
- **Typing was not measured yet** with the movement on and off, as step 5 asks: the screen of the machine was locked. A
  test of the window says that the letter is in the first paint. `--measure-typing` moves as `window.toml` says.
