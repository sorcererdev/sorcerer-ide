//! How long the core reads the repository, what that takes of its memory, and what a key costs meanwhile.

use std::time::{Duration, Instant};

use sorcerer_ide::protocol::commands::{ask::ask, next_message::next_message};
use sorcerer_ide::protocol::main::Watched;
use sorcerer_ide::protocol::messages::{Message, Push, Request, WireWhat};

use crate::harness::Result;
use crate::large_repository::{
    BYTES_OF_A_LONG_FILE, DEFINITIONS_IN_A_FILE, Files, Length, repository_of, write_file,
};
use crate::running_core::{RunningCore, next_reply_on};
use crate::sample::Sample;
use crate::searches::found;
use crate::typing_window::TypingWindow;

/// The pause after a key, about that of a fast person who holds one down.
const BETWEEN_KEYS: Duration = Duration::from_millis(5);

/// Starts a core on a new repository of `files`, and prints how long it takes until all are read, and the memory.
pub fn measure_the_first(files: Files) -> RunningCore {
    let repository = repository_of(files);
    let started = Instant::now();
    let core = RunningCore::serving(repository);
    let served = started.elapsed();
    wait_until_all_is_read(&core.connection_to("main"));
    let read = started.elapsed();

    println!(
        "{} files, {} definitions{}",
        files.count,
        files.count * DEFINITIONS_IN_A_FILE,
        match files.length {
            Length::OfTheirDefinitions => String::new(),
            Length::TenThousandBytes => format!(", {BYTES_OF_A_LONG_FILE} bytes a file"),
        }
    );
    println!("serving after {served:.1?}, all read after {read:.1?}");
    let no_files = Files { count: 0, ..files };
    let empty = RunningCore::serving(repository_of(no_files));
    wait_until_all_is_read(&empty.connection_to("main"));
    println!(
        "memory: {} MiB, and {} MiB with no files",
        core.resident_bytes() >> 20,
        empty.resident_bytes() >> 20,
    );
    core
}

/// Prints how long a reading takes with one file changed, which is one of every file's mark, and with 1,000.
pub fn measure_the_later_ones(core: &RunningCore, files: Files) {
    let watched = core.connection_to("main");
    for changed in [1, 1, 1, 1_000.min(files.count)] {
        // Another name on each run, or the list would be the same and nothing would be told.
        let name = format!("later_{:?}", Instant::now());
        let more = format!(
            "\nfn {}() {{}}\n",
            name.replace(|it: char| !it.is_ascii_alphanumeric(), "_")
        );
        (0..changed).for_each(|number| write_file(core.folder(), files, number, &more));

        let started = Instant::now();
        ask(&watched, &Request::LookAtTheDisk).expect("the request is written");
        next_reply_on(&watched);
        wait_until_told(&watched);
        println!(
            "a reading with {changed} changed: {:.1?}",
            started.elapsed()
        );
    }
}

/// One key from the request to the reply, while a new core reads a repository of `files`, and as many keys after it.
pub fn measure_keys_beside_the_first(files: Files) -> [Result; 2] {
    let core = RunningCore::serving(repository_of(files));
    let watched = core.connection_to("another");
    let mut window = TypingWindow::onto(&core, &Sample::short());
    let mut during = Vec::new();
    while !found(&watched, WireWhat::Definitions, "zzqx").1 {
        during.push(time_of_a_key(&mut window));
    }
    assert!(
        !during.is_empty(),
        "the reading was over before the first key"
    );
    let after = during.iter().map(|_| time_of_a_key(&mut window)).collect();
    let of_keys = |when: &str, times: Vec<Duration>| {
        Result::of(&format!("a key {when}, {} keys", times.len()), None, times)
    };
    [
        of_keys("during the first reading", during),
        of_keys("after it", after),
    ]
}

fn time_of_a_key(window: &mut TypingWindow) -> Duration {
    let started = Instant::now();
    window.type_a_key();
    let elapsed = started.elapsed();
    window.read_pushes_for(BETWEEN_KEYS);
    elapsed
}

/// Asks again each time the core tells of another list, as a window does.
fn wait_until_all_is_read(watched: &Watched) {
    while !found(watched, WireWhat::Definitions, "zzqx").1 {
        wait_until_told(watched);
    }
}

/// Reads until the core tells of another list of definitions.
fn wait_until_told(watched: &Watched) {
    let is_told = |message: &Message| {
        matches!(
            message,
            Message::Push(Push::ListRead {
                what: WireWhat::Definitions
            })
        )
    };
    loop {
        let message = next_message(watched, None).expect("a connection");
        if message.is_some_and(|message| is_told(&message)) {
            return;
        }
    }
}
