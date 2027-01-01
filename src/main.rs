//! The Sorcerer IDE program, and its composition root.
//!
//! This is the one place that builds the real adapters and hands them to the features that need
//! them. It reads the command line, finds the repository, and then does one of three things: it
//! serves the repository (`serve`), it connects an agent to the core that serves it (`tools`), or
//! it sends that core one request and prints the reply. Typed in a repository's folder,
//! `sorcerer-ide read src/a.rs 106@5613ed51.76887934` prints that node's text.
//!
//! The program ends with 0 when all went well, 1 when the core refused the request or could not
//! be reached, and 2 when the command line or the folder is wrong.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};

use sorcerer_ide::agents::Ticket;
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::cli::queries::reply_text::{
    ReplyText, bridge_error_text, core_closed_text, link_error_text, reply_text,
};
use sorcerer_ide::cli::queries::request_of_arguments::{
    Invocation, Standing, help_text, request_of_arguments, request_with_input,
};
use sorcerer_ide::definitions::commands::{
    end_readings::end_readings, read_the_repository::read_the_repository,
    wait_for_a_reading::wait_for_a_reading,
};
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::documents::commands::catch_up::catch_up;
use sorcerer_ide::documents::commands::end_told::end_told;
use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::keep_documents::keep_documents;
use sorcerer_ide::documents::commands::restore_documents::restore_documents;
use sorcerer_ide::documents::commands::wait_for_told::wait_for_told;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::history::commands::{
    end_recording::end_recording, end_the_round::end_the_round,
    follow_changes::follow_changes as history_follows, note_the_held_files::note_the_held_files,
    record_the_next::record_the_next, wait_for_a_change::wait_for_a_change,
};
use sorcerer_ide::history::main::History;
use sorcerer_ide::history::queries::is_it_kept::is_it_kept;
use sorcerer_ide::history::{IsKept, TRIED_AFTER_THE_END};
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::platform::ports::core_sockets::CoreSockets;
use sorcerer_ide::protocol::commands::{
    close_watching::close_watching, listen::listen, pass_told_on::pass_told_on,
    push_list_read::push_list_read, push_tasks::push_tasks, send::send, serve::serve,
    tell_the_ends::tell_the_ends, tell_to_review::tell_to_review,
};
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::Request;
use sorcerer_ide::review::commands::follow_changes::follow_changes as review_the_changes;
use sorcerer_ide::review::commands::keep_review::keep_review;
use sorcerer_ide::review::commands::restore_review::restore_review;
use sorcerer_ide::review::main::Review;
use sorcerer_ide::tasks::ToolsOfTasks;
use sorcerer_ide::tasks::commands::{
    changes_were_followed::changes_were_followed, end_news::end_news,
    stop_every_task::stop_every_task, wait_for_news::wait_for_news,
};
use sorcerer_ide::tasks::main::Tasks;
use sorcerer_ide::tool_server::commands::{
    bridge::bridge, listen_for_sessions::listen_for_sessions, serve_tools::serve_tools,
    stop_serving::stop_serving,
};
use sorcerer_ide::tool_server::main::{SessionListening, ToolServer};
use sorcerer_ide::tool_server::{BridgeEnd, Tool, ToolsLinkError};
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, DiskWatch, RealDisk, Workspace, repository_root};
use sorcerer_ide::workspace::{Event, FilePath};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let Some(text) = help_text(&arguments) {
        print!("{text}");
        return ExitCode::SUCCESS;
    }
    match standing_here() {
        Some(standing) => run(&with_links_followed(arguments, &standing.here), &standing),
        None => {
            report("not inside a Git repository");
            ExitCode::from(2)
        }
    }
}

/// Where the person stands: the current folder and the root of the repository holding it, both
/// absolute and canonical, so the socket and the paths agree whichever way the folder was named.
fn standing_here() -> Option<Standing> {
    let here = std::fs::canonicalize(std::env::current_dir().ok()?).ok()?;
    let root = repository_root(&here)?;
    Some(Standing { root, here })
}

/// The arguments, with each path that is absolute or begins with `..` as the disk names it. The root is named so too, and
/// a path typed another way would not be in it: on macOS, where `/tmp` is a link, `/tmp/r/src/a.rs` becomes
/// `/private/tmp/r/src/a.rs`. No argument that is not a path begins like that.
fn with_links_followed(arguments: Vec<String>, here: &Path) -> Vec<String> {
    let followed = |argument: String| as_the_disk_names_it(&argument, here).unwrap_or(argument);
    arguments.into_iter().map(followed).collect()
}

/// Only the links in the path of its folder are followed: the core judges a file that is a link itself. `None` for any
/// other argument, and for a path that names no file, such as `..`.
fn as_the_disk_names_it(argument: &str, here: &Path) -> Option<String> {
    let typed = Path::new(argument);
    if !typed.is_absolute() && !typed.starts_with("..") {
        return None;
    }
    let path = here.join(typed);
    let folder = folder_on_the_disk(path.parent()?)?;
    let named = folder.join(path.file_name()?);
    named.to_str().map(str::to_string)
}

/// `folder` with its links followed. A new file may be in folders that are not there yet: they stay as they were typed,
/// below the nearest one that is there.
fn folder_on_the_disk(folder: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(folder).ok().or_else(|| {
        let nearest = folder_on_the_disk(folder.parent()?)?;
        Some(nearest.join(folder.file_name()?))
    })
}

fn run(arguments: &[String], standing: &Standing) -> ExitCode {
    match request_of_arguments(arguments, standing) {
        Ok(Invocation::Serve { folder }) => serve_repository(folder.as_deref(), standing),
        Ok(Invocation::Tools { ticket }) => connect_an_agent(&standing.root, ticket.as_ref()),
        Ok(Invocation::Send {
            request,
            stdin_needed,
        }) => send_request(request, stdin_needed, &standing.root),
        Err(usage) => {
            report(usage.trim_end());
            ExitCode::from(2)
        }
    }
}

fn serve_repository(folder: Option<&Path>, standing: &Standing) -> ExitCode {
    let Some(root) = root_to_serve(folder, standing) else {
        report("not inside a Git repository");
        return ExitCode::from(2);
    };
    match listen_and_serve(&WaysIn::to_the_core_at(&root)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            report(&message);
            ExitCode::from(1)
        }
    }
}

/// Serves requests and agents, and passes on what changes to the windows, until a client stops the
/// core; a failure is given in words.
/// The disk is watched from before "serving" is printed, so what another program changes once that line
/// is seen is watched for. That is no promise that it is told of at once: while the disk is busy, macOS
/// tells late.
/// "Serving" is printed once both sockets are bound, so a client or an agent started on seeing
/// that line finds the core; a core that cannot serve prints no such line.
/// The documents and the changes to review that the last core kept are put back between the two: a second `serve` in the same place
/// ends before that when it finds the sockets taken, and nobody can ask this one anything yet.
/// The history is recorded from then on, and what is in line at the end still is, for 5 seconds at most.
fn listen_and_serve(ways_in: &WaysIn) -> Result<(), String> {
    let requests = listen(&ways_in.protocol).map_err(|error| link_error_text(&error))?;
    let sessions =
        listen_for_sessions(&ways_in.tool_server).map_err(|error| bridge_error_text(&error))?;
    put_the_documents_back(&ways_in.documents);
    put_the_review_back(&ways_in.review);
    let _watched_until_the_end = watch_the_disk(&ways_in.disk);
    println!("serving this repository; stop with `sorcerer-ide stop`");
    // It is dropped after the scope has waited for its threads, so after the last event was followed.
    let _records_to_the_end = RecordsUntilDropped::started(&ways_in.history);
    std::thread::scope(|scope| {
        // The guards stand before the threads start: a thread that cannot be started is a panic, and
        // the scope would then wait for ever for the one before it.
        let _agents_stop_too = StopsAgentsWhenDropped {
            tool_server: &ways_in.tool_server,
            sessions: &sessions,
        };
        let _events_end_too = EndsEventsWhenDropped(&ways_in.announced);
        let _readings_end_too = EndsReadingsWhenDropped(&ways_in.definitions);
        let _agents_lists_end_too = EndsAgentsListsWhenDropped(&ways_in.documents);
        // It is dropped before the others: no agent is left without the core that it works with.
        let _tasks_end_first = EndsTasksWhenDropped(&ways_in.tasks);
        scope.spawn(|| serve_agents(&ways_in.tool_server, &sessions));
        scope.spawn(|| pass_events_on(ways_in));
        scope.spawn(|| pass_tasks_on(ways_in));
        scope.spawn(|| pass_agents_lists_on(ways_in));
        scope.spawn(|| read_when_asked(ways_in));
        serve(&ways_in.protocol, requests).map_err(|error| link_error_text(&error))
    })
}

/// Puts back the documents that the last core kept. After a panic in that the core serves all the same, and
/// writes nothing in their place: one bad file would otherwise keep it from starting each time.
fn put_the_documents_back(documents: &Documents) {
    // It is refused only by a closed workspace, and nobody could ask for that yet.
    let restore = || drop(restore_documents(documents));
    going_on_after_a_panic(restore, documents_not_put_back_text);
}

/// Puts back what was to review when the last core ended, in the same way.
fn put_the_review_back(review: &Review) {
    let restore = || drop(restore_review(review));
    going_on_after_a_panic(restore, review_not_put_back_text);
}

/// Watches the repository's folder for changes made by other programs, until what this gives is dropped.
/// A failure is reported once, and the core goes on without.
fn watch_the_disk(disk: &RealDisk) -> Option<DiskWatch> {
    match disk.watch() {
        Ok(watch) => Some(watch),
        Err(reason) => {
            report(&disk_not_watched_text(&reason));
            None
        }
    }
}

/// Ends the agents' sessions when it is dropped: once the core serves no more requests, whichever
/// way that came about, a panic included. Neither way in may call the other, so the end of one is
/// passed on here; without it the core would wait for its agents for ever.
struct StopsAgentsWhenDropped<'a> {
    tool_server: &'a ToolServer,
    sessions: &'a SessionListening,
}

impl Drop for StopsAgentsWhenDropped<'_> {
    fn drop(&mut self) {
        stop_serving(self.tool_server, self.sessions);
    }
}

/// Serves the agents' sessions until they are stopped. A failure is reported at once, and the core
/// goes on answering requests.
fn serve_agents(tool_server: &ToolServer, sessions: &SessionListening) {
    if let Err(error) = serve_tools(tool_server, sessions) {
        report(&agents_cut_off_text(&error));
    }
}

fn agents_cut_off_text(error: &ToolsLinkError) -> String {
    format!("agents can no longer connect: {}", bridge_error_text(error))
}

/// Ends what the workspace announces when it is dropped, as [`StopsAgentsWhenDropped`] ends the
/// agents' sessions: nothing else wakes the thread that passes events on.
struct EndsEventsWhenDropped<'a>(&'a Announced);

impl Drop for EndsEventsWhenDropped<'_> {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// Stops the program of every task when it is dropped, and waits until the last one is gone, which takes 2 seconds at
/// most for each that does not end when it is told to. Then nothing more is told of the tasks.
struct EndsTasksWhenDropped<'a>(&'a Tasks);

impl Drop for EndsTasksWhenDropped<'_> {
    fn drop(&mut self) {
        stop_every_task(self.0);
        end_news(self.0);
    }
}

/// Tells the windows of the tasks each time that something became of one, until the news ends. A panic ends that push only,
/// and the next one has every task again.
fn pass_tasks_on(ways_in: &WaysIn) {
    while wait_for_news(&ways_in.tasks).is_some() {
        going_on_after_a_panic(|| tell_the_ends(&ways_in.protocol), tasks_not_told_text);
        going_on_after_a_panic(|| push_tasks(&ways_in.protocol), tasks_not_told_text);
    }
}

/// Has a `wait_for_told` that blocks return when it is dropped.
struct EndsAgentsListsWhenDropped<'a>(&'a Documents);

impl Drop for EndsAgentsListsWhenDropped<'_> {
    fn drop(&mut self) {
        end_told(self.0);
    }
}

/// Tells the windows each time that an agent changed what a document shows, until the core serves no more. The thread that
/// serves the agent has no way to the windows, and never waits for one. After a panic every window has connected again.
fn pass_agents_lists_on(ways_in: &WaysIn) {
    while wait_for_told(&ways_in.documents).is_some() {
        let tell = || pass_told_on(&ways_in.protocol);
        going_on_after_a_panic(tell, agents_list_not_told_text);
    }
}

/// Has a `wait_for_a_reading` that blocks return when it is dropped, and a reading that runs end early.
struct EndsReadingsWhenDropped<'a>(&'a Definitions);

impl Drop for EndsReadingsWhenDropped<'_> {
    fn drop(&mut self) {
        end_readings(self.0);
    }
}

/// Reads the definitions of the repository each time that a reading is due, and tells the windows what is new, until the
/// readings end. The first is due from the start, and nothing waits for it. A panic ends that reading only.
fn read_when_asked(ways_in: &WaysIn) {
    while wait_for_a_reading(&ways_in.definitions).is_some() {
        // A search says it too when the files cannot be listed.
        let read = || {
            let tell = |what| push_list_read(&ways_in.protocol, what);
            drop(read_the_repository(&ways_in.definitions, tell));
        };
        going_on_after_a_panic(read, repository_not_read_text);
    }
}

/// Passes on what the workspace announces, some events at a time, until the announcements are ended,
/// and once the disk was said to have changed has the workspace look at every file it holds, one in each
/// turn.
///
/// With `(` typed in a window, each block of that file follows the edit, every window that watches is
/// told of it, and then the file is settled if it parses. The windows are told of all the events
/// before any file is settled, since that parses. The look at a file comes last: what it
/// announces is passed on in the next turn, before the next file is looked at. So with ten files open
/// a checkout takes ten looks, and a key typed meanwhile has a chance to go between two. What is to review is kept
/// after each event, once the windows were told of it, and after each look. After each look the
/// documents are kept.
fn pass_events_on(ways_in: &WaysIn) {
    while let Some(heard) = ways_in.announced.wait() {
        for event in &heard.events {
            pass_on(ways_in, event);
        }
        // An end of a task may wait for this. It is written on the thread that tells of the tasks.
        changes_were_followed(&ways_in.tasks, ways_in.announced.taken_up_to());
        settle_the_files_of(ways_in, &heard.events);
        if heard.disk_changed {
            look_at_one_held_file(ways_in);
            keep_what_a_look_found_saved(ways_in);
        }
    }
    // The thread that tells of the tasks may have ended before the last changes were followed.
    going_on_after_a_panic(|| tell_the_ends(&ways_in.protocol), tasks_not_told_text);
}

/// Has the documents and the windows follow `event`. A panic in that leaves some of them without the
/// change, so then the windows start again. The review follows it after that, and the history last.
fn pass_on(ways_in: &WaysIn, event: &Event) {
    let ended = going_on_after_a_panic(|| tell_of(ways_in, event), change_not_passed_on_text);
    if ended == Ended::InAPanic {
        start_the_windows_again(ways_in);
    }
    note_what_is_to_review(ways_in, event);
    note_for_the_history(ways_in, event);
}

/// Does `work`. A panic ends that work only, as it ends only one request: `report_text` is reported,
/// and the core goes on. Ending the core instead would lose the edits that are not saved.
fn going_on_after_a_panic(work: impl FnOnce(), report_text: impl FnOnce() -> String) -> Ended {
    // Unwinding is safe for the reasons `serve` gives: documents too are swapped in whole.
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(()) => Ended::Well,
        Err(_) => {
            report(&report_text());
            Ended::InAPanic
        }
    }
}

/// How a piece of work ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    Well,
    InAPanic,
}

/// Has the documents follow `event`, and tells the windows that watch them.
fn tell_of(ways_in: &WaysIn, event: &Event) {
    follow_changes(&ways_in.documents, std::slice::from_ref(event));
    pass_told_on(&ways_in.protocol);
}

/// Has the review follow `event`, tells the windows what is to review in its files then, and keeps that. After a panic
/// in that no window starts again: the text they show is right, and the hunks go through the missing change before the
/// next one.
fn note_what_is_to_review(ways_in: &WaysIn, event: &Event) {
    let review_and_tell = || {
        let files = review_the_changes(&ways_in.review, std::slice::from_ref(event));
        tell_to_review(&ways_in.protocol, &files);
    };
    going_on_after_a_panic(review_and_tell, change_not_reviewed_text);
    keep_what_is_to_review(ways_in);
}

/// Has the documents follow what they missed, and then every window connect again and read its document.
///
/// The order matters. A window that connects between the two gets a document that is caught up. The
/// other way round it could get one that is not, and never hear of the change that is missing.
fn start_the_windows_again(ways_in: &WaysIn) {
    going_on_after_a_panic(|| catch_up(&ways_in.documents), not_caught_up_text);
    going_on_after_a_panic(
        || close_watching(&ways_in.protocol),
        windows_not_closed_text,
    );
}

/// Settles each file that `events` changed or renamed, once.
fn settle_the_files_of(ways_in: &WaysIn, events: &[Event]) {
    let files_to_settle: BTreeSet<&FilePath> =
        events.iter().filter_map(Event::file_to_settle).collect();
    for file in files_to_settle {
        // What `settle` answers is no fault, whatever it is: a text that does not parse waits for
        // the next edit, one that has moved on is announced again, and a workspace that refuses is
        // closed.
        let settle_it = || drop(settle(&ways_in.workspace, file));
        going_on_after_a_panic(settle_it, || file_not_settled_text(file));
    }
}

/// Has the workspace look at one file it holds, open or set aside, and sees to it
/// that the next turn looks at another if one may wait. Where none waits, the round has ended for the history too.
///
/// After a panic another may wait too. The file that failed has had its turn in the round already,
/// so the turns end. A workspace that refuses is closed, and has nothing more to look at.
fn look_at_one_held_file(ways_in: &WaysIn) {
    let look = || match take_in_from_disk(&ways_in.workspace) {
        Ok(MoreWaits::Yes) => ways_in.announced.nudge(),
        Ok(MoreWaits::No) => end_the_round_for_the_history(ways_in),
        Err(_) => {}
    };
    if going_on_after_a_panic(look, held_file_not_looked_at_text) == Ended::InAPanic {
        ways_in.announced.nudge();
    }
}

/// Keeps the documents and what is to review after a look at the disk, also one that announced nothing. When another program writes
/// the very text that is held, the file is saved from then on, and no event says so. The hash of what was typed
/// is worth a write now. A look that changed nothing of that writes nothing.
fn keep_what_a_look_found_saved(ways_in: &WaysIn) {
    going_on_after_a_panic(
        || keep_documents(&ways_in.documents),
        documents_not_kept_text,
    );
    keep_what_is_to_review(ways_in);
}

/// Keeps what is to review for the next core. It is written after the windows were told, so none of them waits for the
/// disk.
fn keep_what_is_to_review(ways_in: &WaysIn) {
    going_on_after_a_panic(|| keep_review(&ways_in.review), review_not_kept_text);
}

/// Has the history follow `event`, which only puts it in line in memory. A panic in that loses this event for the history
/// and nothing else.
fn note_for_the_history(ways_in: &WaysIn, event: &Event) {
    let follow = || history_follows(&ways_in.history, std::slice::from_ref(event));
    going_on_after_a_panic(follow, change_not_followed_by_the_history_text);
}

/// Has what the looks found in one round be one change of the history. Every event of the round was followed by then: the
/// events of a look come before the next look, and the last one of a round finds that no file waits.
fn end_the_round_for_the_history(ways_in: &WaysIn) {
    let end = || end_the_round(&ways_in.history);
    going_on_after_a_panic(end, change_not_followed_by_the_history_text);
}

/// The thread that records the history, on its own as a write takes long. When this is dropped, once every event was
/// followed, what is in line is still recorded, for 5 seconds at most.
///
/// Nobody joins the thread. One that hangs in a write then, as when another program has the record in use, ends with the
/// program. The record is as whole as before that change.
struct RecordsUntilDropped {
    history: Arc<History>,
    /// Nothing is ever sent. It is cut off when the thread ends.
    ended: Receiver<()>,
}

impl RecordsUntilDropped {
    fn started(history: &Arc<History>) -> RecordsUntilDropped {
        let (ends_with_the_thread, ended) = channel();
        let recorded = Arc::clone(history);
        let record = move || {
            let _ends_with_the_thread: Sender<()> = ends_with_the_thread;
            record_the_history(&recorded);
        };
        let thread = std::thread::Builder::new().name("history".to_string());
        if let Err(error) = thread.spawn(record) {
            report(&recorder_not_started_text(&error));
        }
        RecordsUntilDropped {
            history: Arc::clone(history),
            ended,
        }
    }
}

impl Drop for RecordsUntilDropped {
    fn drop(&mut self) {
        end_recording(&self.history);
        if self.ended.recv_timeout(TRIED_AFTER_THE_END) == Err(RecvTimeoutError::Timeout) {
            report(&last_changes_not_recorded_text());
        }
    }
}

/// Records the changes one after the other until there are no more, first what the held files are at the start. The record
/// is opened at the first change. A panic ends that try only.
fn record_the_history(history: &History) {
    going_on_after_a_panic(|| note_the_held_files(history), held_files_not_noted_text);
    let mut told = IsKept::NothingYet;
    while wait_for_a_change(history).is_some() {
        let record = || drop(record_the_next(history));
        going_on_after_a_panic(record, try_to_record_failed_text);
        let now = is_it_kept(history);
        tell_whether_it_is_kept(&told, &now);
        told = now;
    }
}

/// Says once that the history is not kept, and once that it is again.
fn tell_whether_it_is_kept(told: &IsKept, now: &IsKept) {
    match (told, now) {
        (told, now) if told == now => {}
        (_, IsKept::NotKept { why }) => report(&history_not_kept_text(why)),
        (IsKept::NotKept { .. }, IsKept::Kept) => report(&history_kept_again_text()),
        (_, IsKept::Kept | IsKept::NothingYet) => {}
    }
}

fn change_not_passed_on_text() -> String {
    "the core failed while it passed a change on. No edit is lost: open windows connect again, and \
     then show the change."
        .to_string()
}

fn documents_not_put_back_text() -> String {
    "the core failed while it put the kept documents back, so blocks may be missing. The store is as it \
     was, and nothing is kept until the core is started again."
        .to_string()
}

fn not_caught_up_text() -> String {
    "the core failed again while it caught up with that change. No edit is lost, but an open window \
     may not show every change to the same file from now on."
        .to_string()
}

fn windows_not_closed_text() -> String {
    "the core failed while it had the open windows connect again. No edit is lost, but a window may \
     not show the change: close it and open it again."
        .to_string()
}

fn disk_not_watched_text(reason: &str) -> String {
    format!(
        "the core cannot watch this folder for changes made by other programs: {reason}. All else \
         works, but an open window shows such a change only when a window next gets the focus, or a \
         command names the file."
    )
}

fn file_not_settled_text(file: &FilePath) -> String {
    format!(
        "the core failed while it read the nodes of {file} again after a change. No edit is lost, and \
         open windows show the change. It tries again after the next change to the file."
    )
}

fn held_file_not_looked_at_text() -> String {
    "the core failed while it looked at a file on the disk. No edit is lost, but if the file changed there, \
     an open window may not show that until something in this folder changes again."
        .to_string()
}

fn documents_not_kept_text() -> String {
    "the core failed while it kept the documents after a look at the disk. No edit is lost, and it tries \
     again after the next change."
        .to_string()
}

fn review_not_put_back_text() -> String {
    "the core failed while it put back what is to review, so changes by agents may be missing from that list. \
     The store is as it was, and nothing is kept of it until the core is started again."
        .to_string()
}

fn change_not_reviewed_text() -> String {
    "the core failed while it noted a change as one to review. No edit is lost, and it catches up with the next \
     change to that file. Until then the list of changes to review may be wrong."
        .to_string()
}

fn review_not_kept_text() -> String {
    "the core failed while it kept what is to review. No edit is lost, and it tries again after the next change."
        .to_string()
}

fn tasks_not_told_text() -> String {
    "the core failed while it told the open windows of the tasks. No edit is lost, and it tells them again after \
     the next change to a task."
        .to_string()
}

fn agents_list_not_told_text() -> String {
    "the core failed while it told the open windows of blocks that an agent brought or took out. No edit is lost: they \
     connect again, and then show the list."
        .to_string()
}

fn repository_not_read_text() -> String {
    "the core failed while it read the definitions of this repository. No edit is lost, but a search may miss some. \
     It reads them again when a window next gets the focus or opens a list, or when an agent next searches."
        .to_string()
}

fn change_not_followed_by_the_history_text() -> String {
    "the core failed while it noted a change for the history of this project. No edit is lost. The history goes on \
     with the next change to that file, and may not say who made this one."
        .to_string()
}

fn held_files_not_noted_text() -> String {
    "the core failed while it noted for the history what the open files are now. No edit is lost, and the history goes on \
     with the next change."
        .to_string()
}

fn try_to_record_failed_text() -> String {
    "the core failed while it wrote a change to the history of this project. No edit is lost, and it tries that change \
     three times at most."
        .to_string()
}

fn history_not_kept_text(why: &str) -> String {
    format!("the history of this project is not kept: {why}. No edit is lost.")
}

fn history_kept_again_text() -> String {
    "the history of this project is kept again.".to_string()
}

fn recorder_not_started_text(error: &std::io::Error) -> String {
    history_not_kept_text(&format!("its thread cannot be started: {error}"))
}

fn last_changes_not_recorded_text() -> String {
    "the core ended before the last changes were in the history of this project. The saved files are as you saved \
     them."
        .to_string()
}

/// The two ways into the core of one repository: requests from the command line, and agents'
/// sessions. Both are built on the same workspace, agents and sockets, so an edit made through one
/// is seen through the other, and one lock covers both.
struct WaysIn {
    protocol: Protocol,
    tool_server: ToolServer,
    // What the core passes on, from the workspace to the documents and the review, and out through `protocol`.
    workspace: Arc<Workspace>,
    documents: Arc<Documents>,
    definitions: Arc<Definitions>,
    review: Arc<Review>,
    // It follows the same changes, and only a core that serves records them.
    history: Arc<History>,
    // The tasks of this run, which end before the core does.
    tasks: Arc<Tasks>,
    announced: Announced,
    // What changes the open files from outside. Only a core that serves watches it.
    disk: RealDisk,
}

impl WaysIn {
    /// The ways into the core for the repository at `root`, for the core itself or for a client of
    /// it. A client uses only the link of one of them: its workspace, agents and documents stay empty,
    /// and nothing is announced.
    fn to_the_core_at(root: &Path) -> WaysIn {
        let (workspace, disk, announced) = Workspace::real_watchable(root.to_path_buf());
        let workspace = Arc::new(workspace);
        let agents = Arc::new(Agents::real(root));
        let documents = Arc::new(Documents::real(Arc::clone(&workspace), root));
        let definitions = Arc::new(Definitions::real(Arc::clone(&workspace)));
        let review = Arc::new(Review::real(
            Arc::clone(&workspace),
            Arc::clone(&agents),
            Arc::clone(&documents),
            root,
        ));
        let history = Arc::new(History::real(
            Arc::clone(&workspace),
            Arc::clone(&agents),
            Arc::clone(&documents),
            root,
        ));
        let tasks = Arc::new(Tasks::real(
            Arc::clone(&documents),
            Arc::clone(&agents),
            tools_of_tasks(),
        ));
        let sockets = Arc::new(UnixCoreSockets::for_root(root));
        WaysIn {
            protocol: Protocol::real(
                Arc::clone(&workspace),
                Arc::clone(&agents),
                Arc::clone(&documents),
                Arc::clone(&definitions),
                Arc::clone(&review),
                Arc::clone(&tasks),
                Arc::clone(&sockets) as Arc<dyn CoreSockets>,
            )
            .with_the_history(Arc::clone(&history)),
            tool_server: ToolServer::real(
                Arc::clone(&workspace),
                agents,
                Arc::clone(&definitions),
                Arc::clone(&documents),
                sockets,
            ),
            workspace,
            documents,
            definitions,
            review,
            history,
            tasks,
            announced,
            disk,
        }
    }
}

/// The names of the tools that the agents of tasks get: all of them for a change, and those that change nothing for an
/// answer.
fn tools_of_tasks() -> ToolsOfTasks {
    let names = |tools: &[Tool]| tools.iter().map(|tool| tool.name().to_string()).collect();
    ToolsOfTasks {
        all: names(&Tool::ALL),
        reading: names(&Tool::READING),
    }
}

/// The root of the repository to serve: the one holding `folder` as typed from here, or the one
/// the person stands in when no folder is given.
fn root_to_serve(folder: Option<&Path>, standing: &Standing) -> Option<PathBuf> {
    match folder {
        None => Some(standing.root.clone()),
        Some(folder) => {
            let named = std::fs::canonicalize(standing.here.join(folder)).ok()?;
            repository_root(&named)
        }
    }
}

/// Carries an agent's messages to the core that serves `root` until either side ends. Standard
/// output carries the core's replies and nothing else; anything said here goes to standard error.
fn connect_an_agent(root: &Path, ticket: Option<&Ticket>) -> ExitCode {
    match bridge(&WaysIn::to_the_core_at(root).tool_server, ticket) {
        Ok(BridgeEnd::InputEnded) => ExitCode::SUCCESS,
        Ok(BridgeEnd::CoreClosed) => {
            report(core_closed_text());
            ExitCode::SUCCESS
        }
        Err(error) => {
            report(&bridge_error_text(&error));
            ExitCode::from(1)
        }
    }
}

fn send_request(request: Request, stdin_needed: bool, root: &Path) -> ExitCode {
    let request = match with_new_text(request, stdin_needed) {
        Ok(request) => request,
        Err(message) => {
            report(&message);
            return ExitCode::from(1);
        }
    };
    match send(&WaysIn::to_the_core_at(root).protocol, &request) {
        Ok(reply) => print_reply(&reply_text(&reply)),
        Err(error) => {
            report(&link_error_text(&error));
            ExitCode::from(1)
        }
    }
}

/// The request with its `text` read from standard input, when it needs one.
fn with_new_text(request: Request, stdin_needed: bool) -> Result<Request, String> {
    if !stdin_needed {
        return Ok(request);
    }
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| format!("cannot read the new text from standard input: {error}"))?;
    Ok(request_with_input(request, &input))
}

fn print_reply(shown: &ReplyText) -> ExitCode {
    if shown.success {
        println!("{}", shown.text);
        ExitCode::SUCCESS
    } else {
        report(&shown.text);
        ExitCode::from(1)
    }
}

/// Says `text` on standard error. When that is closed nobody can be told, which is no reason for the
/// core to stop what it does: `eprintln!` would panic.
fn report(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}
