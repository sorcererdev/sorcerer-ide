# Sorcerer IDE: notes for agents

The core of an IDE that edits code as definitions and works with agents through a fixed API.
Three crates in one Cargo workspace: the core (the root crate, laid out by feature), `view/` and
`window/`. [docs/architecture.md](docs/architecture.md) explains it in full; this file is the
short form.

## The architecture rules

- **Features first.** A feature is `src/<feature>/` with `mod.rs`, `main.rs`, `commands/`,
  `queries/` and a private `internals/` holding `domain/`, `ports/` and `adapters/`. The path says
  what the code is for.
- **Commands change, queries read.** A command is the only code that changes state. A query
  changes nothing and never calls a command; a command may call a query of its own feature.
- **`domain/` uses the kernel and std only, and the vocabulary a lower feature re-exports.** No
  ports, adapters, commands, queries or platform. (`agents`' domain names `workspace`'s
  `SessionNumber`, and `documents`' its `Author`, `ChangeMade`, `ChangeNumber`, `EdgesKept`, `FilePath`,
  `FileText`, `LastChange`, `NodeFound`, `NodeMark`, `NodeSought`, `Refusal`, `SessionNumber`, `TextEdit`,
  `TimeOfTheVersion` and `WholeLines`, and `agents`' `ConversationId`, and `definitions`' its `FileMark`, `FilePath`,
  `ListedDefinition`, `Refusal`,
  `TextAndDefinitions` and `ToGit`, and `review`'s its `Author`, `ChangeMade`, `ChangeNumber`, `Definition`,
  `FilePath`, `KEPT_CHANGES`, `LastChange` and `SessionNumber`, and `documents`' `DocumentsRefusal`, and `tasks`'
  `agents`' `ConversationId`, `NotStarted`, `ProgramEnd`, `StopHow`, `ToolCalled` and `WhyFailed`, `documents`'
  `BlockNumber`, `DocumentsRefusal` and `PlaceInFile`, and `workspace`'s `EventsAnnounced`, `SessionNumber` and `short_id`, and
  `notes`'
  `documents`' `Asking`, `AskingState`, `Begins`, `BlockListed`, `BlockNow`, `BlockNumber`, `BlockState`, `DocumentName`,
  `DocumentsRefusal`, `Place`,
  `PlaceAsked`, `Role`, `RoleKind` and `ShownOrAway`, `agents`' `ConversationId`, `workspace`'s `FilePath`, `FolderPath` and
  `Refusal`, and `tasks`' `TasksRefusal`, and
  `history`'s
  `workspace`'s `Author`, `ChangeNumber`, `Event`, `FilePath`, `LastChange`, `Refusal` and `SessionNumber`, `documents`'
  `DocumentsRefusal`, and `agents`' `WhoItIs`;
  `spellbook check` does not see this exception.)



- **Ports speak domain and kernel types.** A port is a `Send + Sync` trait named for what the
  feature needs, not the technology behind it.
- **Only a `main.rs` names an adapter.** Commands and queries depend on port traits; the
  feature's `main.rs` builds the adapters (`real()`, `in_memory()`) and injects them.
- **No I/O outside adapters.** No files, processes, environment, network, console, clock or
  randomness in the kernel, a domain, a command, a query, a port or a feature's `main.rs`. Only
  adapters (a feature's, or `platform/`'s) do I/O. Read the time through the `Clock` port.
- **The kernel is pure and alone.** Deterministic and fast, no ports, and it uses nothing else in
  the crate.
- **Features are reached through their commands and queries.** Never through `internals/`. Calls
  go down the stack of features, never sideways or upward; what travels up is an event a command
  returned.
- **A change is made in one place, and told of in order.** Every command that changes the open files
  runs in `Workspace::change`, which announces its events through the port `Announcements` while the
  command lock is held. The one exception is `close_workspace`, which ends the workspace under the same
  lock and announces nothing. A key never waits for the parse of what it typed: `edit_text` leaves that
  to `settle`. A command on nodes runs in `Workspace::change_worked_out_ahead`, which works it out with no
  lock held and keeps it through `change` only if its file is still the same; so it may run twice and does
  nothing to the disk but read. `delete_file` calls `settle_before_the_lock` and then `change` instead.
  A discard is by the person, but by the disk where that holds another text than the one last seen.
  `documents`' lock is taken before `workspace`'s, never after. A command of `documents` puts what is to
  be told in one line under that lock; whoever called it then calls `pass_told_on`, which is `tell` with
  `push`. `tell`'s own lock and the store's are taken before both, so no command of `documents` calls `tell`.
  A list of blocks never brings a text ahead of the changes that led to it: `put_in_line` puts those before it.
  One thread in `src/main.rs` joins the features: it has the documents follow each event, find their nodes
  again and keep themselves (`follow_changes`), pushes what is told to those who watch, has `review` follow the
  event, pushes what is to review in its files (`tell_to_review`) and has `review` keep itself (`keep_review`), and last
  has `history` follow it, then settles the
  files, then has `take_in_from_disk` look at one held file, open or set aside, once the disk was said to
  have changed, and has both keep themselves after that look too (`keep_documents`, `keep_review`). Once no more
  files wait for a look, the round has ended for `history` (`end_the_round`). After a panic
  in the first two it calls `catch_up` and then `close_watching`, in that
  order. A change on the disk comes in through that command too: the watcher of the folder only gives a
  hint, which names no file, and only the core that serves starts it.
- **A block is a node.** After each event that brings a file new nodes (`FileChanged`, `FileSettled`, and
  `FileRenamed` for the new path), `find_again` finds those of its blocks: it marks the nodes before it takes the
  documents' lock, as a key waits for that lock. An edit from before a guess that touched its block is made only on
  a line kept whole, and never in another block. Only the core that serves reads and writes the store of the
  documents (`restore_documents`, once, before it serves), and it leaves a newer core's store alone. A block that took
  the place of others keeps their numbers while they are away (`stands_for`). `shrink_block` shows them again by the
  rule of an undo, and no save forgets them before.
- **An agent's block says who brought it and why, and one undo takes it back.** The tools `add_blocks` and `remove_blocks`
  change what the document `main` shows and no file, and only for an agent that the person started by themself: one that the editor
  started offers (below). The block keeps the agent's name and one line of why (`Brought`), on
  the wire and in the store. An agent's add never has a shown block go away: where one shows a part of the lines, they are
  refused. An agent takes out only what `blocks` lists: any other number is refused as one that is not there. The window
  tells the core which block its cursor is in
  (`cursor_in`), before an edit typed after the move, and no key waits for the answer. The core uses that for one thing: no
  agent takes that block out, moves it or closes it, nor any while a window that shows the document has not told. What it was told
  can be behind,
  so the window keeps a block that an agent's list leaves out while the cursor is in it, and no key goes into other code.
  All that one agent does to a list is one group of the
  history (`Step::ByAnAgent`) until the person adds, takes out, types, saves, undoes or redoes. It forgets no group that was
  undone, and a person goes on typing in their own group below it, but where it has a block of others away. An undo and a
  redo pass over a group that turns nothing. No agent is told of a block whose file Git ignores, or whose rules cannot be
  told. One thread in `src/main.rs` tells the windows (`wait_for_told`, then `pass_told_on`), as no window asked for the
  change. There it moves no cursor and takes no key: the header says who and why, and the status row says it once.

- **A role is a fact on the block.** What a block is in a document for work with agents (a text, a question, a task, an answer,
  code), which question or task it is of and how far a question is (`Role`) are on the block and in the store and the messages, in
  no text and in no
  second place. A command asks the block for it, and never the name of the document. A block of the code buffer has none.
  `make_block` makes a block with a role, and that is a step that one undo takes back. `set_role` gives it another: that is no
  step, so no undo has an agent go on that has ended. It reaches a block that is away too, until a save forgets it
  (`NoSuchBlock`), and tells nobody of that one. What was at work when the core ended is open in the next one
  (`after_a_restart`).

- **The notes are flat, and an exchange is always in one piece.** No block is under another. An answer, and code that a task
  changed, name their question or task (`of`), and nothing else relates two blocks: nothing is told from the order. An exchange is
  a question or a task, its answer and then the code of it. `Heads::with_order` keeps each in one piece, shown and away, and is the
  one place where a document gets another order or other blocks; what stood in between comes behind. `move_block` has the block
  or the whole exchange change places with what is beside it. It is one step (`Step::Moved`), which holds what stood above
  (`Spot`) and no place in the list, as an answer may come in between. Only reading a store of before format 9 knows depths
  (`old_depths.rs`).
- **A closed block is one row.** `close_block` closes that one block to its header (`Shut`). It is no step and is kept in the store.
  Its text is in every list and in the window all along; an undo that changes it opens it, and an answer that comes opens and
  closes nothing. To all that reads positions in the view it is an empty text with one row, that of its header
  (`Shown::ItsHeaderAlone`): the cursor can be on it, and no key changes, selects, copies or finds what it hides. `tab` and `enter`
  open it and do no more, and a key that begins to type opens it first.

- **What was sent and what was answered stays as it is, and goes as one.** Nobody types in a question or a task that is at work or
  done, nor in an answer (`may_be_typed_in`, `KeptAsItIs`); one that failed or was stopped can be changed again. An undo and a redo
  leave what was typed there before: it is taken out of its group (`what_can_be_turned_of`), and a group with nothing else is
  forgotten. `space x` on a question, a task or its answer takes out that exchange and no other block (`goes_with`): what goes on
  from it is an exchange of its own. On one piece of code of a task that piece goes alone. `space X` clears the notes
  (`all_but_those_at_work`): an exchange at work stays.
  The view says the same from the role, and from its own `enter` until the role comes (`was_sent_just_now`), so no key is sent to be
  refused, and the context `text` (`to_change`, `to_read`, `closed`) lets the mapping have `i` and its like begin a text below.


- **Only a person reviews.** `review` keeps for each file its hunks: the lines that agents wrote and no person typed in
  or accepted, with the reviewed lines they stand for. Each change goes through them once, in order
  (`follow_changes`), by the rule of its author. An undo and the disk review nothing. The review's lock is taken before
  `documents`' and `workspace`'s, never after, no file is parsed under it, and no key in the code takes it. Its store has
  the hunks of the saved text, and only the core that serves reads and writes it (`restore_review`, once, before it
  serves; `keep_review` after each event and look). The store's lock is taken before the review's.
- **Only a person gives a task, and no program outlives it.** `tasks` starts an agent's program with the core's tools, or
  for a question with those that read and those that list and show blocks, and nothing else, and no settings of the
  repository; no tool and no command of the
  command line gives one. The instruction goes
  in by the program's input, never as an argument. The ticket and the program's own text for a fault go in no message, log or
  file. Only the end of its program ends a task. The lock of `tasks` is taken last, and no port or feature is called under it.
  In `src/main.rs` one thread tells the windows of the tasks (`wait_for_news`, `write_ends`, then `push_tasks`), and a guard
  stops every
  program (`stop_every_task`) before the sessions end, after a panic too. An agent that has lost the core ends: a bridge
  that was given a ticket ends the program that started it, unless its input was closed. One without a ticket never does.
- **What an agent does is told as it does it, 10 times in a second at most.** A task keeps what its agent does now (`Doing`) and
  the words of its last saying, 8 KiB at most. `news_due` says when news can be told: 100 ms after the last, and the end of a
  task at once. `push_tasks` sends what is new alone (`Push::Progress`) where nothing else is, to each connection that said in its
  `watch` that it hears progress; any other gets the whole list. Of a call the file, the name or the text that is looked for is
  read and no other argument, as those are code. None of it goes in a log, a store or a file, and no block is made before the
  answer is whole.
- **The notes are the person's, and a question is a block.** `notes` shows the document `notes`: each block is the whole of a
  small file in `.sorcerer-ide/blocks/`, and what it is, a text, a question, a task or an answer, is its role. No mark is in
  any text, and nothing guesses from a text that it is for an agent. `open_blocks` has the list ready, and makes no file where
  there are no notes, as each window asks for it when it opens. It makes blocks of the `notes.md` of an older core, once, and
  sets aside in `removed/` each file that no list names. The first block brings the folder and the `.gitignore` that ignores it.
  No text is lost: a new file is on the disk before a list names it, and none is deleted. No tool of
  an agent takes a path in `.sorcerer-ide/` or names one, none of it is among the files to pick from, and nothing in it is ever
  to review. The tools of the buffer know the document `main` alone.
  `make_here` makes an empty block, a step that one undo takes back, or turns the empty one that the cursor is in.
  `give_block` gives one through `give_task`, and `ask_from_code` gives what was asked in the code and puts it at the end, also
  as the first block there is. What is asked on the start page is about no code, also when a block comes while it is typed, and its
  block names no place. A task carries the block that asks for it (`say_its_block`, `Noted`). `write_answers`, on the thread that
  tells of the tasks and after an undo in the notes, writes the end of those tasks and no other: the role, and the answer as a
  block right behind. It is no step, and the end of a question that was taken out waits until an undo shows it. `notes` has one
  lock, which is taken before all others, and no state.
  A question's ticket has only the tools that read, `blocks` and `add_blocks`, and the core refuses its session every other.


- **What a task changed is code of that task.** As `write_answers` writes the end of a task it asks `review` once what the
  session changed (`changed_by`), keeps the number on the block (`Asking::changed`) and shows the code, closed, behind the answer,
  or behind the task where there is none (`show_code_of`), 20 pieces at most. That is no step. It moves and closes no block that a
  cursor is in; a later task that changed the same lines
  has their block. The end is given only once
  all events announced before it were followed (`note_the_ends`, `changes_were_followed`, `take_the_end`), and nobody waits for that.
  Leaving the notes saves the notes alone (`save_notes`), closed ones too, and no code that they show.



- **What is made on an exchange goes on from it, in a copy.** A question or a task that is made on a question, a task or an
  answer keeps the number of that question or task (`Begins::From`), so no move changes what it goes on from. Given, it goes on
  from that one where it is done, and else from what that one goes on from (`goes_on_from`). No person is shown it, no agent is
  told of it, and nobody waits for one
  that is at work. An earlier conversation never changes, as the agent goes on in a copy. Where it is gone (`NotTakenUp`, which
  the missing first line of the program says and not its words) the task is forgotten and the block is given again, once, with
  no conversation (`give_anew`). A conversation is in the store of the documents and on the command line of a program,
  and in no message, log or other file; what the store says is one is a UUID, or the store is not read.


- **An agent that is started in the editor is told all that the person has in it.** `what_is_seen` writes the notes and the code
  buffer as one text, closed blocks and what is not saved too, and every task and question is given it as it starts, one that goes
  on from another too. An answer says there which block it answers and code which task changed it, and no other relationship is told.
  It has 256 KiB at most: where it would have more the code buffer has its places alone, and then the notes
  farthest from what is asked go, which is said. No code is in it whose file Git ignores, or whose rules cannot be told. It goes
  in by the program's input and in no message, log or file. How many bytes an agent was sent, and when, is on the block
  (`Asking::sent`). No tool gives the notes: an agent that connects by itself is shown none of them.
- **An agent that is started in the editor shows nothing. It offers.** For its session (`was_started_here`) `add_blocks` keeps
  the places (`offer_blocks`), each once and 20 at most, and `remove_blocks` is refused (`OnlyThePerson`). They are with the
  question or the task once it has ended (`Asking::offered`), and its header or that of its answer says how many. Only the person's
  `enter` there shows them in the code (`show_offered`), as one step of the person that one undo takes back. What is gone by
  then is counted and said. Nothing asks and nothing waits.


- **Code in the notes is a block like any other there.** `put_code` puts a definition or a file below the block that the cursor is
  in, and below the whole exchange where that is in one: one step that one undo takes back, and `of` nothing. Code that is there
  already is gone to, and where a part of it is there it is refused
  (`APartIsShown`): no text is in a document twice, and no block goes away for it. Code that a person put there stays where it is
  when a task changes it (`show_code_of`); only code that is `of` a task goes to a later one.
  Each list and the tree ask for a block through `View::ask_to_show`, which alone knows the buffer. `enter` on code in the notes
  goes to the same line of the code.



- **What is done to the files is kept for good, in order, and nobody is named for text they did not write.** `history`
  folds the events of `workspace` into changes (`follow_changes`): a person's typing is one at the save, or when an agent
  goes on from it or an old version comes back into the file, an agent's change is one at once, and what the disk did in one
  round of looks is one by nobody
  (`end_the_round`). They wait in a line in memory, and one thread hands them in, the first one first, each time the same
  under one id (`record_the_next`). No key, no save and no push waits for it, and the end of the core for 5 s at most. No
  text goes in, also not as what was there before, unless Git's rules for its own path were read and do not ignore it
  (`by_the_rules_of_git`, `LeftOut`). What nobody can say is `NotKnown`, never a guess. Other typed text that was not saved
  is not kept. The draft's lock is taken before `documents`' and `workspace`'s, never after; the
  line's is taken last, and nothing is called under it. Only the adapters of `history` name Leyline, whose record it is, and
  only the core that serves opens one. The records are in the person's own folder, or in the one that `SORCERER_HISTORIES`
  names: only `tests/support/the_program.rs` starts the program in a test or a benchmark, and an agent that starts a trial
  core sets it.

- **Only a person asks for the history.** `versions_at` and `version_lines` read it, for the window and the command line, and
  no tool of an agent does. They read on a connection of their own and begin no record. Another program can have the record
  in use as it is opened: nobody waits for that longer than 100 ms, and it is said. The definitions are cut by the store's
  own rules (`DefinitionNames`), and a name that several have is told by the text, never guessed. What is of a file that Git
  ignores now, or of the editor's own, is not shown, also not as what was there before. Of text that is not saved an answer
  has the counts alone. Only a window has a version brought back. `bring_back` types its text over the definition through
  `documents`, by the person, as one group that is not saved, and only where the definition is word for word what the list was
  read with (`seen`). The draft's lock is held from that edit until the draft knows of it, so it is in the history once and
  names its version.
- **The list of the repository is swapped in, then told of.** `definitions` keeps each file's text and definitions with
  the mark that the file had before it was read, and reads only a file whose mark is another. Its lock is held to take or
  to swap a value and for nothing else: no file is read, nothing is searched and no feature is called under it. One thread
  in `src/main.rs` reads (`wait_for_a_reading`, `read_the_repository`, and `push_list_read` for what is new). Only
  `look_at_the_disk` asks for a reading, and no reply and no key waits for one, but for an agent's two tools `find` and
  `search`: they ask for one and wait for it (`wait_for_a_new_reading`), so that an agent finds what it has just written.
  The list has the files that Git ignores too, but for those in an ignored folder with more than 1,000 entries. Such a
  file is listed and never read: it has no text and no definitions, and no tool of an agent is given one.
- **A folder is read when it is asked for, and no deeper.** `inside` says what is in the folders and the files that a
  window names: a folder's first 1,000 entries from one look at the disk (`folder` of `workspace`), each with whether Git
  ignores it, and a file's definitions, from the list where the file still has the mark it was read with, else from one
  parse. One reply does a moment's work and leaves out the paths it has not come to. Nothing below is read, nothing named
  `.git` is given, and a link is named and never followed. It takes no command lock and changes nothing. Only the adapter
  `DiskFiles` knows what Git ignores.
- **`mod.rs` and `lib.rs` hold declarations only.** `lib.rs` exists so `tests/` can reach the
  features; `src/main.rs` is the program and the composition root. This holds everywhere,
  including the test support under `tests/`: every `mod.rs` holds module lines and re-exports.

`src/cli/` is the command line as pure queries (arguments to a request, a reply to text): no
ports, no adapters, no I/O. `src/main.rs` is the program and reads, prints and composes. A
feature's open files are state behind one lock (`workspace`); its public vocabulary is
re-exported by `mod.rs` with `pub use`, and `protocol`'s message types are the public
`messages.rs`.

The rules above are the core's. The two other crates have their own, short:

- **`view/` (`sorcerer-ide-view`) holds what to show, as plain values.** Input goes in and a frame
  comes out. It does no I/O outside `view/src/link/` (the core's socket, the clock, the files it
  looks for: a person's mapping file is one, and the system's time zone), and no toolkit type. It rests on the core as a
  library, for its messages, the kernel's matching of a text (`kernel/sought.rs`) and its making of a text from words
  (`kernel/words.rs`).


- **No key is handled outside the mapping.** A key, a click, the drag and the wheel find their
  action in a mapping file (`view/src/keys/vim.toml` is the built-in one). The one default is an
  unbound typed character, which is `insert_text` with the prompt open or `typed = "into_the_text"` in
  force, and `cancel` otherwise, as any other unbound key is. Each list to choose from (what is found in the
  repository, what to add, the lines of the document) is the prompt with rows
  under it, so an unbound typed character goes into its line. What the core is asked for the rows of what is found
  follows from that line alone: while they are of another line they are due, and a key that takes or chooses one waits.
  While a question is open (`prompt == question`)
  only a key bound to `answer_yes` and the wheel keep their action: any other key or a click is `cancel`. While a
  panel is open (`panel` is not `closed`), over the document or beside it, only the layers whose condition names
  `panel` are in force, and any other key is `cancel`: no key reaches the code. Over the document a click or a drag is
  `cancel` too. Beside it they find their action in those layers, as a key does. What a
  mode changes is a setting of a
  layer (`cursor`, `rests`, `selection`, `move`, `typed`). Only `view/src/keys/built_in.rs` may say
  "Vim"; no file of `view/src/` or `window/src/` names a mode (`normal`, `visual`, `insert`), which is a
  context the mapping declares.
- **The view shows the core's text and no other.** What is typed is shown once the core has made the
  edit, but for two things drawn at the cursor: a composition that is still open, and what a begun
  sequence of keys has typed (the `j` of `j k`), which is sent only when the next key makes it text. The
  blanks that a row begins with where a line goes on are drawn and are no text: no cursor goes into them and
  nothing copies them. A
  block is drawn without the indentation its lines share, and only `view/src/actions/in_the_file.rs` turns
  an edit of the drawn text into one of the file. A
  change of the list of blocks is taken as the core pushes it, with no reading of the document; only a
  push that is missing has it read again. A list that is taken leaves the line of the cursor on its row of the
  window, or with the cursor out of sight the first row seen of a block that is left, and nothing slides. A block
  whose text is not its file's now (`lost`, `unreadable`)
  keeps the last text shown, to read and copy and not to change; only `view/src/out_of_date.rs` names
  these states. One of them is the window's own: a block that an agent took out (`taken_out`) stays with its last text
  until nobody is in it and nothing is begun or in line. An edit in it is let go, `u` brings it back, and the core is told
  of no block there. A list that names no agent takes its blocks out at once. One request is in flight at a time on each of
  the two links (the code's and the notes'), beside a
  `cursor_in`, which nobody waits for; what is
  pressed meanwhile waits in line. The window
  reads each link on one thread and writes it on another, and its own thread waits for the core for 4 ms at
  most. A third thread works out the colors of long blocks, and the window's own thread never waits for
  it.
- **A line becomes rows in one place.** `view/src/selections/row_starts.rs` breaks a long line into rows, and a
  block keeps where each row begins beside where each line does. All else asks `DocumentText` for a row: nothing
  else compares a text with the width of the window. A byte is on one row, that which begins with it. `up` and
  `down` go by rows; with a count, behind an operator and with whole lines selected they go by lines of the file.
  The window tells how many columns fit, and breaks nothing; the tree's are taken from them before the lines are
  broken.
- **The tree is beside the document, and has the keys while it is seen.** `tree` opens it (`panel == tree`) and
  `close_panel` takes it off the screen: there is no tree that is seen and has no keys. It holds what is open, by
  path, and what the core said is inside each (`view/src/tree.rs`). An open path is due when it opens, when a push
  names its file or tells of another list, and when the person comes back; while the tree is closed nothing is asked.
  The core is asked for all that is due in one request, behind all else, and what its reply leaves out is due again. A
  key waits only for rows that were never read: those in a path that it opened, or, behind `tree`, the whole way to the
  code (the root where there is no cursor). These are asked for in one request and nothing else with them. `take_row`
  waits for its block. A row is
  marked by the blocks of the copy and by nothing that the tree keeps. `View::columns_for_the_text` alone takes the
  tree's columns from those that the code's pane has.
- **The history is a panel, and only `enter` waits for it.** `history` opens it over the document (`panel == history`) at once, and
  its rows come with the answer. Its question goes behind all else that is to be sent and has the number of its opening: an
  answer for another opening changes nothing. The rows are read once, and only `read_again` and a step down on the last one
  have them read anew, so no save moves a row. One row is open at a time. `bring_back` waits for the rows and for the core, as
  what is pressed behind it is for the code. The panel closes once the version is back, or at once where the code has that
  text already, which is said. Where it does not come back the panel stays and says why, and the keys behind are let go. No
  row waits for the rows of a panel that is gone: every panel comes and goes through `set_the_panel`, which ends that row.
- **The window has two views, and shows one or both side by side.** `view/src/buffers.rs` holds the view of `main` and that
  of `notes`, each on its own link, and says which has the keys: a key (`other_buffer`, `to_the_code`, `to_the_notes`) or a
  click gives them, and the wheel does not. It alone shares out the columns that the window tells; a pane has at least 40,
  and a window too narrow for two shows one. A window opens with both (`open_with_both`) and the keys in the code; only where a
  key asked for both is it said that there is no room. Neither view reads the other's state: a view asks to go over
  (`view/src/view/going_over.rs`), and the keys pressed behind that go along. No panel is seen without the keys: whatever
  gives them to the notes closes the one that is open in the code. The window keeps what moves for each pane
  (`window/src/pane_motion.rs`), and a pane that opens or closes slides nothing. `keep_here` and `take_back_here` decide
  only on the marks that were shown when the key was pressed.
- **A pane with no block says what it is for.** That is the start page (`view/src/start_page.rs`), which has no rows, no cursor
  and no state: it is there while the document was read, has no block and no panel is over it. It names the keys that the mapping
  in force has. The pages of the code and of the notes have the same rows, so they are level, and each has a drawing of its own.
  In empty notes `first_note` makes the first one; with a block there it cannot run.

- **What an older core would do wrongly, it is to refuse.** The core that serves can be older than the window. A question is
  a request of its own (`ask_question`) and no field of `give_task`, which such a core would read past and have the code
  changed. So is what is given at no code (`give_at_no_code`). `view/src/older_core.rs` alone turns the refusal of an
  unknown request into words for a person. An older window reads what is told of a task at no code too: its file is empty
  and its lines are 0 and 0. The notes are asked for with `open_flat_notes`, which an older core refuses, and the window shows
  none until the core is a newer one. An older window, which would read them as one text or as nested blocks, asks with
  `open_notes` or `open_note_blocks`, and is refused (`older_window`).

- **`window/` (`sorcerer-ide-window`) is the only crate that names the toolkit (GPUI).** One
  element paints the view's frame. GPUI is a dependency on macOS only: on another system the
  program says so and ends, so `--workspace` builds everywhere. Every module file of `window/src/`
  starts with `#![cfg(target_os = "macos")]`; `lib.rs` and `main.rs` do not.
- **What moves in the window is a distance that a spring closes.** `window/src/moving.rs` keeps how far the text and the
  cursor's four corners are drawn from where the frame has them; a new frame changes their places, and the distance
  takes up the difference. The text slides only by `Frame::scrolled`, which the view counts when a person moves
  the window, and never for an edit, a push or a list. What was not on the screen has no distance, so a panel, a list and
  the first paint are in place. At rest no frame is asked for, and a typed letter is in the first paint. Every timing is
  in `window/src/timings.rs`. The one switch is `cx.reduce_motion()`, which only `start.rs` sets, from the person's
  `window.toml` and from macOS; the tests' windows have it on, but for the tests of movement.
- **A star stands for what is at work, and nothing for a wait of less than 250 ms.** A star (`✦`) is before the header of an
  agent that works, and stands for a wait for the core once that lasts. The view has no clock: it names each wait
  (`View::core_waits`), the window times it (`CORE_WAIT`) and gives it back (`Input::CoreWaitedFor`). No text says
  `reading…`, and none moves for a star: that of an answer stands in the margin left of the status row. One timer turns all
  stars (`STAR_STEP`), and only while one was painted, the window is the active one and movement is on.
- **What an agent does now stands below its question, and is no text.** `view/src/below.rs` draws one line there (`Row::Doing`), or
  the words so far, laid out as the block that the answer will be (`text_of_words` of `kernel/words.rs` makes both), so no row
  moves when it comes. No cursor goes there and nothing copies it: half a window goes through it with the cursor left behind, and a
  click there moves nothing. What comes leaves the row of the cursor where it is, or with the
  cursor out of sight the first row seen. A clock counts in the header and in the status row; the window tells the view the time
  (`Input::TimeIs`).

- **Two things move by themselves: the stars, and what shows an agent at work.** The light over a header that glows, a line that
  pushes out the one before (`lines_pushed.rs`) and a glow that fades (`glowing.rs`) ask for each frame of the display while they
  are seen, and the clock has one timer, which goes off with each second while one was painted. All of it runs only while the
  window is the active one. With movement off the clock alone goes on. What was not painted before neither pushes nor fades.

- **The core never names the view or the window.** The view's tests are in `view/tests/` and need
  no window; the window's are in `window/tests/` and run on macOS only. The two new crates declare
  `rust-version = "1.100"`; the core keeps 1.90.

`spellbook check` enforces the mechanical half (`.sorcerer/spellbook/rules.toml`), the view's and
the window's rules too; scry reviews the rest (`.sorcerer/scry.toml`). Keep CLAUDE.md, scry.toml,
rules.toml and docs/architecture.md in step.

## Changing code through the core


Edit and Write are denied here (`.claude/settings.json`): every change to a file's text goes
through the `mcp__sorcerer__` tools, and a core must be serving (CONTRIBUTING.md). Twelve of the
fifteen read and change code. `blocks` lists what the person's buffer shows, `add_blocks` shows
more there and `remove_blocks` takes blocks out, and none of the three changes a file.


- **No core serving, or the tools gone: say so and stop.** Ask the person to run
  `sorcerer-ide serve` and reconnect (`/mcp`); do not write the file another way.
- **Find, read, change.** `search` finds a text and `find` a name anywhere in the repository; `nodes`
  finds a node of one file (filter by kind), `read_node` reads it,
  `replace_node` changes it, `insert_node` puts text `after` or `before` a node, `delete_node`
  takes one out with its lead and its trailing comment. Use the id you read (after
  `replace_node` on a whole node, the one its reply gives).
- **Five kinds of file have nodes:** `.rs`, `.toml`, `.md`, `.json`, `.yml` and `.yaml`. Any
  other file, and one that does not parse (also one typed broken), is one node: replace it whole,
  exactly (a last line end you leave out is lost). Ask `nodes` for a kind: `section`, `paragraph`,
  `list_item`, `pipe_table_row` (Markdown); `table`, `pair` (TOML); `block_mapping_pair`,
  `block_sequence_item` (YAML); `pair`, `object` (JSON). For a row, a dependency or a list item,
  name its neighbor and `insert_node`; text after the last `use` joins the `use`s: go `before`
  the next item.
- **Only the first line of a text is indented for you.** Every later line carries the indent it
  is to have in the file, as `read_node` shows. `replace_node` cannot move the first line of a
  node (a doc comment put in flush stays flush: `cargo fmt` repairs Rust). In YAML, text that
  would land outside its place is refused, but a wrong indent inside it is not always: `docs:`
  with `  runs-on: x` below it lands as two neighbors. Compare the new nodes and the text in the
  reply with what you meant. In JSON a new last member goes before the last one, with a comma.
- **Files:** `create_file` makes one, `delete_file` (the id of the file's own node, from `nodes`
  with kind `file`) removes one, `rename_file` moves one. Those two hit the disk at once; every
  other change waits for `save_file`.
- **Save before `cargo` and `git`.** The shell, Read and Grep see only the disk.
  `unsaved_files` must say nothing before a commit, a merge or a switch of branch.
- **The shell may not change a file's text:** no `sed -i`, redirect, `cp`, `mv` or
  `git checkout -- <file>`. `cargo fmt`, `cargo add`, the generators (`spellbook new|sync`) and
  `git` (commit, merge, switch) write files as part of their work: list nodes again after. Notes
  in folders git ignores (`.superpowers/`) may be written.
- **The tools act on the folder the session started in:** in a Git worktree (or a subagent in
  one) they would change the main folder. A worktree needs its own core and session (from the
  code, not tried).
- A file that "changed on disk since it was opened" is for the person to settle: stop and say so.
  The command line's `replace`, `insert`, `delete`, `create`, `delete-file`, `rename`, `save`,
  `discard`, `stop`, `add` and `remove` (the last two change the core's state: they add a block to a
  document and take one out) are the person's too: an agent never runs them. `document`, `review` and `history` only read.
  An agent shows code with `add_blocks`, which says who did it, and takes a block out with `remove_blocks` only when it is
  asked to.


## Adding code

- Make new features, commands, queries and ports with the generators, then fill their holes:
  `spellbook new feature|command|query|port --set …` (see CONTRIBUTING.md for examples).
  `spellbook holes` lists the holes still open.
- Module lists in `lib.rs` and most `mod.rs` files are spellbook regions
  (`.sorcerer/spellbook/regions.toml`): add a module by creating its file and running
  `spellbook sync`, never by typing the `mod` line. CI runs `spellbook sync --check`.
- Where a rule cannot be checked by spellbook, do not write a script beside it: note the gap so
  spellbook can be improved.

## Tests

- Tests are at the service level, in `tests/`: build the feature with `in_memory()` and drive it
  through its commands and queries.
- Tests are fast, deterministic, isolated and parallel: no sleeping, no shared state, a fixed
  clock (`FixedClock`), no order between tests.
- No test touches the network or calls a model.

## Other conventions

- Commits are signed off (`git commit -s`).
- Nothing private goes in the repository: no paths on one machine, no private notes or
  repositories, no personal names or addresses.
- Plain words, short sentences and American spelling in documents and comments.

## How the code reads

1. **One level per body.** A function either names its steps or does one step's detail. Never both.
2. **A function that tells a story is short.** The top function of a file reads as the list of
   what happens, in order; each line is a call whose name says the step.
3. **Section comments become function names.** A comment such as `// the units to send, in batches`
   marks where a helper belongs.
4. **Log and report text lives in its own functions** (`log_…`, `…_text`), so the logic reads
   without it.
5. **Helpers sit below their caller, private, in reading order.** A reader goes down the file and
   does not leave it. No helper file of unrelated odds and ends.
6. **Arguments that travel together become a small struct with methods.**
7. **Names.** The established word first; a made-up word only where none exists. No abbreviation a
   newcomer cannot expand (`rq`, `cnt`, `res`). A name says what the thing is for, not how it
   is made (`units_not_yet_reviewed`, not `filter_units`).
8. **Doc comments in plain words, with an example.** A newcomer can follow them: full sentences,
   the real numbers ("at most 3 findings per file"), what a return value means, a short worked
   example where the behavior is not obvious. No CAPITALIZED argument names, no jargon. A comment
   inside a body explains a *why* the code cannot (a rule, a trap), never a *what*.
9. **What the code relies on is a type.** An order, or a step's result that is the next step's only
   input, is a type whose constructor guarantees it. A meaningful `bool` is an enum.
10. **Immutable by default, where it stays readable.** Return new values over `&mut self`; a fold
    over a loop with a flag; recursion with what is left over a reassigning loop. Keep a local
    `mut` when the immutable form reads worse.

**The method:** write the function's story as numbered plain comments in its body, then refactor
until each comment is obvious from the code, then move the story into the doc comment and drop
the inline ones the code now says.

What the rules do not ask for: a wrapper that only renames one call; a helper named after
mechanics (`process_item`, `handle_reply_2`); a split so fine that the detail is more than two
jumps from the story; comments that repeat the code.

clippy stops a function over 100 lines (`clippy.toml`); an exception is an `#[expect]` with its
reason. The limit is a tripwire: a shorter function is still held to the rules.
