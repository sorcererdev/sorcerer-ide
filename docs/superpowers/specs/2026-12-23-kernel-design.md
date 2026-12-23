# The kernel: text, the tree, node ids and edits

2026-12-23. Status: **approved 2026-12-23; built.** Build step 2.

## 1. Why

Every feature above the kernel talks about the same few things: a file's text, the syntax tree
over it, a piece of that tree (a node), and a change to the text. If each feature had its own
idea of these, they could not hand work to each other. The kernel is the one shared vocabulary,
and the one place that answers the question the whole IDE rests on:

> The text changed. Where did each node go?

For example: a teammate leaves a note on one test. You then insert another test above it, an
agent edits the assertion inside it, and `git pull` rewrites the file around it. After each of
these the note must still be on that test, or the IDE must say plainly that it lost it.

Earlier prototypes answered the question and measured the answer on real history. They also
showed three faults this design removes:

- two id systems side by side, one for definitions and one for every other node;
- undo applied as a text diff, which can move a note onto an equal neighbour (section 3.2);
- ids that silently name another node after a grammar update (section 4.4).

## 2. The example file

Every example below uses this file, `money.test.ts`. It is 233 bytes and is called **version
A**. The column on the left is the byte offset at which each line starts.

```
  0  import { roundMoney } from "./money";
 38
 39  describe("roundMoney", () => {
 70    it("rounds half up", () => {
101      expect(roundMoney(2.005)).toBe(2.01);
143    });
149
150    it("keeps whole cents", () => {
184      expect(roundMoney(4.2)).toBe(4.2);
223    });
229  });
```

Parsed as TypeScript it has 62 nodes. The ones the examples use, by position in the tree:

| Position | Kind | Bytes | Text |
|---|---|---|---|
| 0 | `file` | 0 to 233 | the whole file |
| 10 | `call_expression` | 39 to 231 | `describe("roundMoney", …)` |
| 13 | `string` | 48 to 60 | `"roundMoney"` |
| 18 | `expression_statement` | 72 to 148 | `it("rounds half up", …);` |
| 19 | `call_expression` | 72 to 147 | `it("rounds half up", …)` |
| 38 | `arguments` | 135 to 141 | `(2.01)` |
| 40 | `expression_statement` | 152 to 228 | `it("keeps whole cents", …);` |
| 41 | `call_expression` | 152 to 227 | `it("keeps whole cents", …)` |
| 49 | `expression_statement` | 188 to 222 | `expect(roundMoney(4.2)).toBe(4.2);` |
| 58 | `number` | 206 to 209 | the first `4.2` |
| 61 | `number` | 217 to 220 | the second `4.2` |

Positions 18 to 39 are the first test and everything inside it; 40 to 61 are the second test.
"The second test" below means node 41. Hashes are shown shortened to eight digits, and the
digits themselves are only illustrative.

## 3. Goals, non-goals, anti-goals

**Goals**

- Plain types for text, an edit, a tree, a node id and a map between two trees.
- One function that carries nodes from an old tree to a new one, given what is known about the
  change.
- Undo and cut and paste keep a node's identity, by saying which bytes came back.
- Every answer says how it was reached: seen exactly, moved, or guessed.
- A benchmark for every function that runs while someone types, with a budget.

**Non-goals** (each belongs to a later step)

- Parsing. The kernel receives a tree; it does not make one (section 5.3).
- Which file a node is in, and following a renamed file. An id here is within one file: the
  kernel cannot tell `money.test.ts` from a copy of it with the same text.
- What a definition is. That `roundMoney` in `money.ts` is a function other code calls is said
  by a code index, in `workspace`.
- Storing anything: maps, saves, notes. The kernel keeps no state.
- Looking a node up across many versions, such as "where is this test now, forty saves later?".
  The kernel gives one step; `workspace` and `history` chain the steps.
- The undo stack. The kernel can reverse a change and move a position through a change; who
  undoes what, and when, is not decided here.

**Anti-goals**

- A guess that looks like a fact. After `git pull` nobody saw which bytes moved where, so
  whatever is worked out from the diff is marked as a guess.
- An id that is generated (a counter, a random value) or that depends on the machine. Two
  people who open version A must get the same id for the second test.
- A rule that names a language, a framework or a library. Nothing in the kernel knows that
  `it(...)` is a test.
- Anything that reads a clock, a file or the environment, or whose result depends on the
  iteration order of a hash map.

## 4. Approaches

Three choices shape the kernel. Each was decided on 2026-12-23.

### 4.1 What a node id is

In version A the second test is node 41. A third test, `rounds half down`, is inserted above
it, giving version B, where the same test is node 63.

1. **An id is a place in one exact version. Chosen.** In A the test's id is
   (`3bece321`, 41, `77717dd9`): the hash of A's text, the position, the hash of the node. In B
   it is (`691aef6e`, 63, `77717dd9`). `carry` is what says that 41 became 63. Making an id
   costs nothing, nothing is stored per node, and every machine with the same text agrees on
   it. The price: asking whether two ids are the same node needs the maps between their
   versions.
2. **An id is a birth name:** (the version where the test first appeared, its position there),
   the same in A and in B. One name for life, compared directly. Rejected: to name the test you
   are looking at in B you must walk back through every earlier version to find where it first
   appeared, or store an id for each of the 84 nodes of B; and two machines agree on the name
   only if they share every save.

### 4.2 How a change is described

1. **Every edit says how it is known: exact, moved or guessed. Chosen.** Section 5.2.
2. **Every change is a diff of two texts.** Simplest, and what the prototype did for undo and
   for changes from outside. Rejected because of this case: you copy the test
   `keeps whole cents` to start a new one from it, so for a moment the file holds it twice. A
   teammate's note is on the original. You delete the copy above it by mistake and undo. A
   diff sees one test become two equal tests and cannot tell which of them came back; in the
   prototype the note ended up on the copy.

### 4.3 Where the parser lives

1. **Outside the kernel. Chosen.** The kernel's tree is plain data. A parser behind a port of
   `workspace` builds it: for `money.test.ts` it hands over 61 spans such as
   (`call_expression`, 152 to 227). The shared vocabulary does not depend on one parsing
   library or on any grammar, and a code index could supply the tree later.
2. **Inside the kernel.** Parsing is deterministic, so it would be allowed. Rejected: it ties
   every feature to the parsing library and compiles the grammars for TypeScript, Rust and
   every other language into the kernel.

## 5. Design

### 5.1 Text

`Text` is an immutable value holding UTF-8. Applying an edit returns a new `Text`; the old one is
still valid, and the two share what did not change. Behind the type is a rope, so an edit to a
large file does not copy the file. Nothing outside the kernel names the rope library.

Example: typing `5` after the first `4.2` of version A gives a new text of 234 bytes. Version A
is still there, still 233 bytes, so the tree and the ids made from it stay usable while the new
text is parsed. In a file of 5,000 lines the same keystroke copies about a kilobyte, not the
file.

The one unit of position is the **byte offset**. A range is a pair of offsets. Line and column
are worked out from a `Text` when a caller needs them: byte 209 of version A is line 9, 25 bytes
in. An offset inside a character is refused: in `it("formats €4.20", …)` the `€` is three bytes,
and an edit that starts one byte into it is an error, not a broken text.

### 5.2 Edits, changes and kept bytes

An **edit** is one of three kinds.

- **Exact.** "Insert `5` at byte 209." It was seen as it happened: typing, or a tool that named
  the range.
- **Guessed.** The same shape, but worked out by a diff. Nobody saw it happen. A guessed edit
  also carries the range that was diffed: the whole file after `git pull`, or bytes 152 to 227
  when a tool replaced the text of the second test.
- **Moved.** "Insert at byte 70 the bytes 70 to 150 of version A." The inserted bytes are bytes
  that existed before, and the edit names the version and the range they come from. Undo and
  paste after cut are moved edits.

A **change** is an ordered list of edits that takes one text to the next. Each edit's offsets
refer to the text as the edits before it left it. Example: a teammate renames the suite to
`"roundMoney: cents"` and adds a test `rounds negative amounts` between the two. As a change
that is: insert `: cents` at 59, then insert the 91 bytes of the new test at 157. The second
offset is 150 in version A; it is 157 because the first edit already added 7 bytes.

**Kept bytes** are a statement about two named versions: which bytes of the first are in the
second, and where each run of them landed. For the teammate's change, from A to the new text:

| Bytes of A | Where they are now |
|---|---|
| 0 to 59 | 0 to 59 |
| 59 to 150 | 66 to 157 |
| 150 to 233 | 248 to 331 |

Kept bytes are one-to-one: a byte lands at most once. Each run has one of three kinds of
evidence:

- **exact:** it stayed in place and lies outside every diffed range;
- **guessed:** it stayed in place inside a diffed range, so the diff could have lined it up
  differently;
- **moved:** a moved edit put it there.

Each run also says whether its bytes **stayed in place** or **were moved**, apart from its
evidence. The two usually go together, but joining kept bytes (below) can weaken a run's
evidence and never changes where its bytes are. Example: in version A you move the second test
above the first, in one change: delete bytes 149 to 229 (the blank line and `keeps whole
cents`), insert at 70 the bytes 150 to 229 of A as a moved edit, and insert a blank line at 149.
The second test's bytes 150 to 229 are now at 70 to 149, moved; the first test's bytes 70 to 149
stayed in place and are now at 150 to 229. Then `git pull` brings the teammate's rename, which
`diff` gives as a guessed insert of `: cents` at 59 with the whole file as the diffed range.
Joined, every run is guessed, and the run of bytes 150 to 229 of A, now at 77 to 156, is still
marked moved.

Kept bytes are either **whole** (they describe everything that happened between the two
versions, so a byte they do not mention is gone) or **partial** (they vouch for some bytes and
say nothing about the rest).

The kernel works out kept bytes in three ways.

- **From a change**, whole, between its old and its new text. Everything outside the replaced
  ranges stayed in place. A moved edit that names the change's own old version adds a moved run
  for those of its bytes that the change removed from their old place, looking at the change as
  a whole, whatever the order of its edits (cut then paste, or paste then cut). Bytes that also
  stayed in place were copied, not moved, and count as new text.

  Example: in version A you move the test `rounds half up` below `keeps whole cents`. That is
  one change of three edits: delete bytes 70 to 150 (the test and the blank line after it);
  insert a blank line at 149; insert at 150 the bytes 70 to 149 of A, as a moved edit. The kept
  bytes are:

  | Bytes of A | Where they are now | Evidence |
  |---|---|---|
  | 0 to 70 | 0 to 70 | exact |
  | 70 to 149 (`rounds half up`) | 150 to 229 | moved |
  | 150 to 229 (`keeps whole cents`) | 70 to 149 | exact |
  | 229 to 233 | 229 to 233 | exact |

  Had you copied the test instead (the same insert without the delete), bytes 70 to 149 would
  still be in place, and the pasted text would count as new.

  Of two moved edits that bring the same bytes, the earlier moved them and the later copied
  them. Example: delete bytes 70 to 150 of A, then insert them at 70 and again at 150, all in
  one change. Bytes 70 to 150 are moved, to 70 to 150; the second paste, now at 150 to 230, is
  new text; and bytes 150 to 233 stayed in place, now at 230 to 313.

- **From a moved edit that names an earlier version**, partial, between that version and the
  change's new text: the one run the edit names. Between the change's own two texts those
  bytes are new. The undo example in section 5.5 uses this. The kernel cannot check that the
  bytes are no longer alive somewhere in the current text, because that needs the maps in
  between. The caller vouches for it; `workspace` holds those maps. Reversing a delete always
  satisfies it.

  The same rule holds for two such edits: the earlier brings the bytes back and the later is a
  copy. With the delete of bytes 70 to 150 and the agent's rename of section 5.5, a change of
  two undos, inserting bytes 70 to 150 of A at 77 and again at 157, gives partial kept bytes
  "bytes 70 to 150 of A are at 77 to 157" for the first and none for the second.

  The whole kept bytes of the change also record the **brought** ranges: the ranges of the new
  text that moved edits brought from another version, copies included. For the single undo they
  are 77 to 157. Those bytes are new text between the change's own two texts; `carry` uses the
  ranges to leave them to the partial kept bytes (section 5.5).

- **By joining.** Kept bytes from A to B and from B to C join into kept bytes from A to C. A
  joined run takes the weakest evidence of its parts (guessed, then moved, then exact), was
  moved when either part was, and the result is whole only when both parts are. Example: you
  type the new test `rounds half down` above the second test, one key at a time. That is 81
  changes of one byte each. Joined, they say: bytes 0 to 150 of A stayed in place, and bytes 150
  to 233 are now at 231 to 314, exact.

  A diffed range of the first kept bytes keeps its range in A and has its range in B moved on
  to C. A diffed range of the second has its range in B moved back to A, to the smallest range
  holding every byte of A that landed in it, and is dropped when none did. Example: you type `5`
  at 209, giving 234 bytes, and then `git pull`'s diff over all of them, 0 to 234, adds
  `: cents` at 59. Joined, the diffed range is 0 to 233 of A, now at 0 to 241. In the other
  order, the pull's diffed range is 0 to 233 of A, at 0 to 240 after it, and moved on through
  the keystroke, now at 216, it is again 0 to 241.

  A brought range of the first kept bytes is moved on to C the same way, and is dropped when
  nothing of it is left. Text typed inside it, or right at either edge, is counted in: after the
  single undo above, typing `5` at 147, just after the restored test's `2.01`, makes the brought
  range 77 to 158.

Other functions:

- `diff(old, new)` gives a change made only of guessed edits. It compares lines first, then
  characters inside the changed lines. Given version A and the teammate's text above, it gives
  the same two inserts, at 59 and at 157, each marked guessed with the whole file as the diffed
  range. Whether the new test went in before or after the blank line between the tests cannot
  be known from the two texts; the diff picks one, which is why it is a guess. `diff` of two
  equal texts gives no edits, and so no diffed range: for version A and itself the kept bytes
  are one exact run, 0 to 233, and all 62 nodes carry across exact.
- A change can be **reversed**, given the text it applied to. The reverse takes the new text
  back to the old one byte for byte, whatever kinds the original edits were: every range the
  change inserted is deleted by an exact edit, and every range it removed comes back as a moved
  edit naming the old version. The reverse of "insert `5` at 209" is "delete bytes 209 to 210".
  The reverse of "delete bytes 70 to 150 of A" is "insert at 70 the bytes 70 to 150 of A".
- A position or a range can be **moved through** kept bytes. After the 81 keystrokes above,
  byte 209 of A (just after the first `4.2`) is byte 290, and the second test, bytes 152 to
  227, is at 233 to 308. For a range this gives the span from its first kept byte to its last.
  A position whose byte is gone goes to where the next byte after it that stayed in place
  landed, or to the end of the new text if there is none; so does the end of the old text, and
  any position past it. Moved bytes are passed over, as they are no longer next to it. In the
  move of the second test above the first, byte 149 of A, the blank line the move deleted, goes
  to 229, where byte 229 of A (`});`) landed: bytes 150 on are the moved test. After the pull
  it goes to 236. Were stayed or moved read from the evidence, which the join made guessed for
  every run, the moved test would look as if it stayed, and byte 149 would go to 77, inside it.

A change is refused, and nothing of it applied, when an edit says something that cannot be
true of the text:

- an edit's range is outside the text, ends before it starts, or has an end inside a character
  (section 5.1);
- a moved edit's text is not as long as the bytes it names: the text `  it(` (5 bytes) for bytes
  70 to 149 of A (79 bytes);
- a moved edit names bytes of the change's own old text, and its text is other bytes: after
  deleting the first test, a moved edit that says it brings back bytes 70 to 149 of A, the first
  test, but whose text is the second test's lines, also 79 bytes. It would hand the first test's
  identity to the second test's text;
- a diffed range is past the end of the old text, or has an end inside a character: 0 to 10,000
  in version A;
- a guessed edit's range is not inside its diffed range, as the edits before it left that range.
  The diffed range is in the change's old text and the edit's range in the text the earlier edits
  left, so the diffed range is moved through those edits first. A guessed insert at 59 with the
  second test's range, 152 to 227, as its diffed range is refused. After an exact insert of
  `: cents` at 59 that diffed range is at 159 to 234, and a guessed edit inside that is accepted.

### 5.3 The tree

A `Tree` is plain data: its nodes in pre-order, each with a kind (a name such as
`call_expression`), a byte range, a parent and a hash. Node 0 is the kernel's own, of kind
`file`, and covers the whole text. A tree also says whether its parse was clean.

The kernel builds a tree from a text and a list of (kind, range) spans in pre-order, which a
parser supplies. For the one-line file `const total = roundMoney(sum);` (31 bytes with its line
end) a TypeScript parser supplies eight spans:

```
program               0 to 31
  lexical_declaration 0 to 30    const total = roundMoney(sum);
    variable_declarator 6 to 29  total = roundMoney(sum)
      identifier      6 to 11    total
      call_expression 14 to 29   roundMoney(sum)
        identifier    14 to 24   roundMoney
        arguments     24 to 29   (sum)
          identifier  25 to 28   sum
```

Building checks that the spans nest and lie inside the text, leaves out spans of zero width
(a parser reports a missing `)` as a node zero bytes wide), adds node 0 and computes the
hashes, giving a tree of nine nodes. A list that does not nest is refused: `identifier` 6 to 11
followed by `call_expression` 10 to 29 overlaps without one being inside the other. So a `Tree`
that exists is always well formed.

A node's **hash** covers its kind, its own bytes (those not inside a child) and its children's
hashes, in order. It is computed from the leaves up, so hashing a whole tree is linear in the
size of the file.

- Equal kind, equal bytes and an equal shape give an equal hash: the two `4.2` numbers of
  version A (nodes 58 and 61) both hash to `4412e5fd`.
- Equal kind and equal bytes with another shape of children give a different hash. Under
  today's TypeScript grammar the string `"roundMoney"` (node 13, bytes 48 to 60) has a child,
  the `string_fragment` `roundMoney` (node 14, bytes 49 to 59). Under the earlier grammar of
  section 5.4, which had no node for the text inside a string, the same string has no child, and
  its hash differs. Step 3 of `carry` (section 5.5) pairs the descendants of two equal nodes by
  position, which is sound only because equal hashes mean equal shapes.
- A different kind gives a different hash: the name `roundMoney` in the import and the string
  `"roundMoney"` in `describe` are not equal.
- Nothing is normalised: `toBe(4.2)` and `toBe( 4.2 )` have different hashes, so a reformatted
  node is a changed node.

The **version** of a file is the hash of its text: `3bece321` for version A. Two files with the
same text have the same version; which file is meant is said beside the id, by `workspace`.

### 5.4 Node ids

A `NodeId` is three facts: the version, the node's position in that version's tree, and the
node's hash. The second test in version A is (`3bece321`, 41, `77717dd9`). It is worked out
from the tree and never generated.

Finding an id in a tree gives the node only when the tree is of that version and the node at that
position has that hash. Otherwise the answer is "not found".

Example: an id for the second test was made while the grammar had no node for the text inside a
string. Under that grammar the test was at position 38. The grammar is updated and now has such
a node, so three strings earlier in the file each add one, and position 38 of version A is now
the arguments `(2.01)`. Its hash is not the test's hash, so the old id is reported as not found
instead of naming `(2.01)`.

One node has a different id in every version it lives through: (`3bece321`, 41, …) in A and
(`691aef6e`, 63, …) in B. That is by design: `carry` is the link between them.

### 5.5 Carrying nodes across a change

`carry(old tree, new tree, kept bytes)` gives a **map**: pairs of an old node and the new node
it is, each with how that was decided. The map is one-to-one and never pairs nodes of different
kinds. Both trees must be clean, and the kept bytes must be between those two versions;
anything else is refused with an error.

With whole kept bytes, an old node without a partner is gone and a new node without one was
created. The rule, in order; each step looks only at nodes the earlier steps left unpaired:

0. The file node is always the file node.
1. **Untouched.** An old node whose bytes all lie in one kept run is the new node of the same
   kind at exactly the place that run landed, if there is one. Where several nested nodes share
   one kind and one range, they pair outermost with outermost, inwards.
2. **Touched.** Among nodes with at least one kept byte: old node N and new node M are the same
   when M is the smallest node of N's kind that contains all of N's kept bytes, and N is the
   smallest old node of that kind that contains all of M's kept bytes. Smallest is the shortest;
   of two equally short, the one deeper in the tree. The step repeats until it pairs nothing
   more.
3. **Equal text, inside diffed ranges only.** A still unpaired old node and a still unpaired
   new node with the same hash are the same node, when both lie inside a diffed range and that
   hash occurs once among such unpaired nodes on each side. Their descendants pair by position.
   Old nodes are looked at longest first, so a statement pairs before what is inside it, and
   each hash is counted once, when its turn comes, among the nodes still unpaired at that
   moment. A new node inside bytes brought from another version is left out, here and among
   the descendants that pair by position: those bytes belong to the partial map, and the two
   maps must not both claim one node (see "undo after someone else's edit" below).
4. Everything else is gone or created.

With partial kept bytes, only step 1 runs, the file node is not paired, and a node without a
partner is not mentioned: the map says where the vouched-for nodes went and nothing else.

Each pair is marked:

- **guessed** when the old node lies inside a diffed range, when it has kept bytes and every one
  of them is in a guessed run, and always in step 3;
- otherwise **moved** when all of the node's kept bytes are in runs that were moved;
- otherwise **exact**.

The second case is for joined kept bytes, whose diffed range in A can end before a node does
when the node's last bytes were deleted. Example: you select from the second test's assertion,
byte 184, to the end of the file and delete it, leaving 184 bytes that do not parse. Then
`git checkout` gives back the text of A, which `diff` of the 184 bytes and A finds as one
guessed insert of 49 bytes at 184, with 0 to 184 as the diffed range. Joined, the kept bytes are
one guessed run, bytes 0 to 184 of A, and the diffed range is 0 to 184 of A. The second test
(node 41, 152 to 227) reaches past that range, but only with bytes that were deleted: every one
of its kept bytes, 152 to 184, is guessed. So it pairs with node 41 marked guessed, as do
`describe(…)` (node 10), the file node and every other pair. The 13 nodes of the assertion,
positions 49 to 61, kept no byte and lie in no diffed range of A, so they are gone and the 13
new ones are created. The smallest form of the case: in `aaaaabbbbbccccc`, a node over 3 to 12,
an exact delete of 8 to 15 and then `diff` to `zaaaaabbb`. Carried in two steps the second step
marks the pair guessed; with the kept bytes joined it is guessed too.

**Worked example: inserting a test.** You add `rounds half down` above the second test: 81
bytes at byte 150 of version A, giving version B.

- Bytes 0 to 150 stayed in place and bytes 150 to 233 are now at 231 to 314.
- The second test, node 41 at 152 to 227, lies in the second run. In B there is a
  `call_expression` at exactly 233 to 308: node 63. Step 1 pairs them, and the 20 nodes inside
  the test the same way.
- `describe(…)` and the five other nodes that enclose the insert have bytes on both sides of
  it. Step 2 pairs each with the smallest node of its kind around those bytes, which is itself.
- The 22 nodes of the new test have no kept bytes. They are created.
- Every pair is exact.

**Worked example: typing one character.** You type `5` after the first `4.2`, at byte 209.

- The number `4.2` (node 58, bytes 206 to 209) is all kept, but no number sits at exactly 206
  to 209 any more: the number there is now `4.25`, 206 to 210. So step 1 passes it on, and step
  2 pairs it with `4.25`, the smallest number around its three kept bytes.
- The 18 nodes around it, from `(4.25)` out to the whole program, pair by step 2 as well.
- The other 42 nodes, among them the whole first test, are untouched.
- No position changes and every pair is exact.

**Worked example: a change from outside.** `git pull` brings the teammate's change from section
5.2. `diff` gives the two guessed inserts, with the whole file as the diffed range.

- The second test is in the run that moved from 150 to 248. Step 1 pairs node 41 with the
  `call_expression` at 250 to 325, node 65.
- The string `"roundMoney"` (node 13) kept its first eleven bytes and its closing quote; step 2
  pairs it with `"roundMoney: cents"`.
- The 24 nodes of `rounds negative amounts` are created.
- Every pair is marked guessed, so a feature can say "followed by a guess" where it matters.

**Worked example: a tool replaces one node.** An agent replaces the text of the second test,
changing both `4.2` to `4.25`. The change is the diff of the test's old and new text, with the
test's range, 152 to 227, as the diffed range.

- The test (node 41) and the 20 nodes inside it are guessed.
- The statement around it, `describe(…)` and the whole first test are exact: each has bytes
  outside the diffed range that were seen to stay.

**Worked example: moving a test.** The move from section 5.2, `rounds half up` to below
`keeps whole cents`, in one call:

- The first test's bytes are one moved run. Step 1 pairs its statement (node 18) with the
  statement now at 152 to 228, and all 22 of its nodes, positions 18 to 39, become positions
  40 to 61, marked moved.
- The second test's 22 nodes become positions 18 to 39, exact.
- A note on either test is still on it.

**Worked example: undo straight away.** In version A you delete the first test and the blank
line after it, bytes 70 to 150, giving version B (153 bytes), and undo at once.

- A to B: the first test's 22 nodes are gone. The second test, node 41, is untouched and is
  node 19 of B.
- The undo is the reverse of the delete: "insert at 70 the bytes 70 to 150 of A". It gives back
  the text of A, and equal text is the same version, `3bece321`.
- So every id made in A is valid again as it stands, the first test's included. Nothing has to
  be matched.
- A note that followed the second test to node 19 of B follows it back to node 41 by step 1.

**Worked example: undo after someone else's edit.** As above, but between your delete and your
undo an agent renames the suite to `"roundMoney: cents"`: seven bytes inserted at 59, giving
B2. Your undo takes B2 to C, and C is a new version of 240 bytes.

1. The undo is the reverse of your delete with its position moved through the agent's edit:
   "insert at 77 the bytes 70 to 150 of A".
2. `carry(B2, C)` with the change's whole kept bytes: the 80 inserted bytes are new there. The
   second test is untouched and a note on it stays on it.
3. `carry(A, C)` with the partial kept bytes of the moved edit, bytes 70 to 150 of A now at 77
   to 157: step 1 pairs the first test's statement, node 18 at 72 to 148 in A, with the
   statement at 79 to 155 in C, and the 21 nodes inside it likewise, marked moved. The file node
   is not paired: a partial map leaves it out.

The first test has its own identity back, and nothing was matched by its text. The two maps
must not disagree. The second pairs only nodes that lie wholly inside the inserted bytes, and
steps 1 and 2 of the first can pair none of those, as the whole kept bytes keep no byte there.
`describe(…)`, which reaches outside them, is paired once, by `carry(B2, C)`. How a lookup uses
the second map belongs to `workspace` and `history`.

Step 3 of the first map could pair such a node by its text, when a diff is joined to the undo,
and that is why it leaves out new nodes inside brought bytes. Example: you delete the first test
as before, giving B (153 bytes), but then `git pull` brings a teammate's change that removed the
second test's assertion, bytes 104 to 143 of B, giving 114 bytes. You undo your delete, which
brings bytes 70 to 150 of A back at 70. With the pull and the undo joined, B's diffed range 0
to 153 is at 0 to 194 of the new text and covers the 80 brought bytes, 70 to 150. The deleted
assertion's `expect`, `roundMoney` and `toBe` (nodes 31, 34 and 37 of B) are unpaired, and the
restored test holds one of each. Step 3 would pair them, while the partial map pairs nodes 31,
34 and 37 of A with the same three new nodes. With the rule the whole map leaves the restored
test's 22 nodes, positions 18 to 39, created, and the partial map pairs them with 18 to 39 of
A.

**Worked example: equal text typed by hand.** A note sits on the assertion
`expect(roundMoney(4.2)).toBe(4.2);` (node 49). You delete that line, and later type the same
line into the test `rounds half up`. Both edits are exact, so no diffed range exists and step 3
does not run. The typed line is a new node and the note stays lost. Had the same two steps
arrived as one change from outside, step 3 would pair the two lines, marked guessed: the line's
statement, node 49, kept no byte, and pairs with the statement at 147 to 181, node 40 of the
new tree. The two `4.2` numbers inside it (nodes 58 and 61) share one hash, so on their own
neither would pair; the statement is longer, its turn comes first, and they pair by position,
with nodes 49 and 52.

**Putting back an old version of a node that still exists** is not a moved edit. Example: the
second test now expects `4.25`, and you restore it as it was in version A. The test is alive, so
its old bytes are not free to come back as another node. It is a replace of the test's text, as
in the tool example, and the test keeps its identity as a touched node.

**When the file does not parse.** Nodes are carried only between two clean trees. Example: you
start typing the new test above the second one. After `it("rounds half down", () => {` and a
line end, 33 bytes in, the braces do not balance and the parse is not clean. It stays that way
until the closing `});`. Nothing is carried during those keystrokes. While the file is broken,
the second test is where its old range lands when moved through the kept bytes so far: 185 to
260 after the first line. When the parse is clean again the 81 changes are joined and carried
in one step, and the result is the first worked example.

**Known limits, accepted.**

- **One replace that splits a test loses its id.** An agent replaces `keeps whole cents` with
  two tests: one that keeps the old first line and has a new assertion, and a new test
  `keeps fractions of a cent` that holds the old assertion. The old test's kept bytes now lie
  in both, so no single test contains them all, and step 2 pairs it with neither. Both tests
  are new and a note on the old one is lost. Replacing the test and creating the other in two
  calls keeps the id.
- **A guessed change can pair the wrong one of two equal nodes.** With the test copied as in
  section 4.2, a `git checkout` that removes one of the two equal tests gives a diff that
  cannot know which. The pair is marked guessed, and the text on both sides is identical.
- **Maps do not always compose.** `const total = roundMoney(sum);` is edited to
  `format(roundMoney(sum))` and then to `format(sum)`. Carried in two steps, the call
  `roundMoney(sum)` is first wrapped and then deleted, and `format(sum)` is a new call. Carried
  in one joined step, `format(sum)` is the old call with a new name, because it is the smallest
  call around the kept bytes `(sum)`. An answer may depend on the versions in between.

### 5.6 Files

Flat, in `src/kernel/`: one file per idea (text, edit and change, kept bytes, diff, tree, node
id, carry). Names are the builder's.

## 6. Dependencies

Each needs a licence that fits Apache-2.0, checked when it is added.

- A rope library, a hash function and a text diff library, used by the kernel.
- For tests and benchmarks only: a parsing library with the TypeScript and Rust grammars, and a
  property-testing library.

The kernel never iterates a hash map where the order could reach a result.

## 7. Tests

The kernel is tested with plain values, in `tests/`.

- Every worked example in this document is a test, by name, on `money.test.ts` as written in
  section 2, with the numbers given here. Where the implementation disagrees with a number in
  this document, one of the two is wrong and the difference is settled before going on.
- Small trees are also written by hand through a test-only helper that turns nested brackets
  into spans, so most other tests need no parser: `(call (name) (args (name)))` is a tree of
  five nodes with the file node.
- The prototypes' hard cases are rewritten as tests: two equal neighbours, an insert at a node's
  edge, a node that grows, nested nodes of one kind and one range.
- Property tests: a map is one-to-one and never crosses kinds; a change followed by its reverse
  gives the old text, and so the old version and its ids; a whole map and a partial map into the
  same tree never claim the same new node; joined kept bytes agree with applying the changes
  one after another; moving positions through kept bytes agrees with the text.

The comparison with a code index on a real repository's history needs Git and the parser, so it
comes with build step 3.

## 8. Benchmarks

`cargo bench` runs a small harness of our own. For each function it prints the median and the
99th percentile against the budget, and fails when a budget is missed. It parses one Rust file:
a generated one of 5,000 lines (about 30,000 nodes) by default, so it runs anywhere, or a real
one named by an environment variable.

| Function | What is measured | Starting budget (99th percentile) |
|---|---|---|
| apply one edit to a text | typing one character in the middle of the file | 50 µs |
| kept bytes of one typed edit | the same keystroke: the new text, its version and its kept bytes | 1 ms |
| move a position through a change | the cursor of a second window after that keystroke | 10 µs |
| build a tree with hashes from spans | the whole file | 5 ms |
| carry after one typed edit | the keystroke above, old tree to new | 5 ms |
| diff, then carry | one line of the file changed on disk | 10 ms |
| kept bytes of a large diff | applying the diff of the file and the file with every other line changed on disk: 2,500 edits | 50 ms |

The output looks like this (the numbers are made up):

```
apply one edit            p50   3 µs   p99   9 µs   budget  50 µs   ok
carry after a typed edit  p50 1.1 ms   p99 1.8 ms   budget   5 ms   ok
```

The first run on the reference machine replaces these budgets with measured numbers plus
headroom (three times the worst 99th percentile of three runs, rounded up to two significant
figures, with no budget below 5 µs). The budgets now in force, and the runs they come from, are
in [docs/measurements/2026-12-23-kernel.md](../../measurements/2026-12-23-kernel.md). CI runs
the benchmarks to prove they work and reports the numbers without failing on them, because
shared runners are too noisy to judge.

## 9. What you can run at the end

- `cargo test`: the kernel's cases, including every worked example above by name.
- `cargo bench`: the table of timings against budgets.

## 10. Calls made by the author, open to overrule

- Byte offsets as the one unit of position; UTF-8 only.
- A rope behind our own `Text` type.
- The version of a file is the hash of its text.
- Inside one change, moved bytes that also stayed in place are a copy and count as new text.
- For a moved edit that names an earlier version, the caller vouches that the bytes are no
  longer alive; the kernel cannot check it.
- A guessed edit carries the range that was diffed, and every node inside that range is marked
  guessed, including nodes whose text did not change. A node that reaches outside the range is
  not, unless every byte it kept is guessed.
- A run says whether its bytes stayed in place or were moved (`Place`), apart from its evidence,
  because a join can weaken evidence but cannot undo a move.
- Putting back an old version of a node that still exists is a replace, not a moved edit.
- A partial map pairs only nodes that lie wholly inside the moved bytes.
- Our own benchmark harness rather than a benchmarking library, so a budget can fail the run.
- CI reports benchmark numbers but does not fail on them.
- The starting budgets in section 8.
- No budget is below 5 µs: a developer's machine cannot hold a tighter one without failing at
  random.
- A budget may be above its starting number when the measurements say so: building a tree has
  9.8 ms against a starting 5 ms.
- The version of a text is worked out the first time it is asked for and remembered, so a text
  is hashed whole at most once.
- Written fresh; no code is copied from the prototypes.

## 11. Left to the builder

Type and function names, how a kind is stored, the encoding of kept bytes and of a map, the size
of the hashes inside an id, and the layout of the test helper.
