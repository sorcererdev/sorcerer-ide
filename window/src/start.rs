#![cfg(target_os = "macos")]
//! The program: it finds the core serving the repository it was started in, settles a view of
//! `main` on it, and opens one window over that view until the window is closed.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use async_channel::Receiver;
use gpui::{
    App, AppContext, Bounds, Entity, QuitMode, TaskExt, TitlebarOptions, Window, WindowBounds,
    WindowOptions, px, size,
};
use gpui_platform::application;
use sorcerer_ide_view::color::GrammarColors;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::keys::mapping::Mapping;
use sorcerer_ide_view::keys::mapping_at_start::{KEYS_FILE, mapping_at_start};
use sorcerer_ide_view::link::asked_on_a_thread::AskedOnAThread;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::find_core::{Standing, find_core, path_from_the_root};
use sorcerer_ide_view::link::own_files::own_file_text;
use sorcerer_ide_view::link::reading::FromTheLink;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::link::socket_core_link::SocketCoreLink;
use sorcerer_ide_view::link::time_zone::local_time;
use sorcerer_ide_view::sorcerer_ide::cli::queries::reply_text::link_error_text;
use sorcerer_ide_view::sorcerer_ide::protocol::messages::LinkError;
use sorcerer_ide_view::view::View;

use crate::coloring::color_on_a_thread;
use crate::document_window::{DocumentWindow, title_of};
use crate::measuring::{MEASURE_TYPING, Measuring};
use crate::messages::read_on_a_thread;
use crate::settings::{Movement, Settings, WINDOW_FILE, settings_at_start};
use crate::stderr_log;
use crate::system_motion;

/// The document the window shows.
const DOCUMENT: &str = "main";

/// The document that shows the person's notes, on a connection of its own.
const NOTES: &str = "notes";

/// How long each reply of the opening exchange is awaited.
const REPLY_WAIT: Duration = Duration::from_secs(5);

/// Runs the program with the `arguments` of its command line, and gives its exit code. They are the file
/// to show, if any, or the hidden [`MEASURE_TYPING`] and what to measure.
pub fn run(arguments: &[String]) -> ExitCode {
    match arguments {
        [asked, what @ ..] if asked == MEASURE_TYPING => measure_typing(what),
        _ => start(arguments.first().cloned()),
    }
}

/// Runs the program with `typed`, the file named on its command line, if any, and gives its exit
/// code.
///
/// Started in a repository whose core serves, with `src/platform/adapters/fixed_clock.rs`, it
/// opens one window titled `sorcerer-ide — Sorcerer IDE` with that file at the top of `main`, and
/// ends with 0 once the window is closed. Outside a repository it ends with 2; with no core serving
/// it says so, opens no window and ends with 1. A file the core refuses still opens the window,
/// with the refusal in the status row.
fn start(typed: Option<String>) -> ExitCode {
    open_with(typed, own_file_text(KEYS_FILE), |_, _, _| {})
}

/// Measures typing, as `arguments` say, in the repository the program was started in. It ends with 2 where
/// the arguments are no good, and anywhere but in the system's temporary folder: it types into a file.
fn measure_typing(arguments: &[String]) -> ExitCode {
    let in_a_scratch_folder =
        standing_here().is_some_and(|(standing, _)| Measuring::may_type_in(&standing.root));
    match Measuring::of_arguments(arguments) {
        Some(measuring) if in_a_scratch_folder => {
            let file = measuring.file.clone();
            open_with(Some(file), None, |document, window, cx| {
                measuring.begin(document, window, cx)
            })
        }
        _ => {
            eprintln!("{}", cannot_measure_text());
            ExitCode::from(2)
        }
    }
}

/// Opens the window with the file `typed`, and with the keys of `own`, and gives it to `once_open`. It moves as the
/// person's `window.toml` says, and has the theme named there, while typing is measured too.
fn open_with(
    typed: Option<String>,
    own: Option<Result<String, String>>,
    once_open: impl FnOnce(Entity<DocumentWindow>, &Window, &mut App) + 'static,
) -> ExitCode {
    stderr_log::install();
    let Some((standing, here)) = standing_here() else {
        eprintln!("{}", not_in_a_repository_text());
        return ExitCode::from(2);
    };
    let show = typed.map(|typed| path_from_the_root(&standing, &here, &typed));
    let (settings, fault) = settings_at_start(own_file_text(WINDOW_FILE));
    let view = with_the_notice(fault, view_with_the_mapping(show, own.clone()));
    let Standing { root, repository } = standing;
    match settled(view, &root) {
        Ok(code) => {
            let notes = Opened::of_the_notes(notes_with_the_mapping(own), &root);
            run_the_window(code, notes, repository, settings, once_open);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", link_failure_text(&error));
            ExitCode::from(1)
        }
    }
}

/// The repository the program was started in, and the folder it was started in, canonical, as
/// [`path_from_the_root`] needs it. `None` outside a repository.
fn standing_here() -> Option<(Standing, PathBuf)> {
    let here = std::fs::canonicalize(std::env::current_dir().ok()?).ok()?;
    let standing = find_core(&here)?;
    Some((standing, here))
}

/// `view`, a view of `main`, on the core serving the repository at `root`, settled: the document has come and
/// the file it is to show, when the document has no block of it, is added at the top or refused. The link it
/// settled on comes with it.
fn settled(mut view: View, root: &Path) -> Result<Opened, LinkError> {
    let link = watching(root, DOCUMENT)?;
    settle(&mut view, link.as_ref(), REPLY_WAIT)?;
    Ok(Opened::read(view, link, root, DOCUMENT))
}

/// A new connection to the core serving the repository at `root`, which watches `document`. What is asked on it
/// is written on a thread of its own, so that a core that does not read holds up no key.
fn watching(root: &Path, document: &str) -> Result<Arc<dyn CoreLink>, LinkError> {
    let socket = SocketCoreLink::watching(root, document)?;
    Ok(Arc::new(AskedOnAThread::over(Arc::new(socket))))
}

/// A view on its link, and what the thread that reads the link tells of it.
struct Opened {
    view: View,
    link: Arc<dyn CoreLink>,
    messages: Receiver<FromTheLink>,
}

impl Opened {
    /// `view` on `link`, which watches `document` of the core that serves the repository at `root`. The link is read on a
    /// thread of its own from now on.
    fn read(view: View, link: Arc<dyn CoreLink>, root: &Path, document: &'static str) -> Opened {
        let root = root.to_path_buf();
        let messages = read_on_a_thread(Arc::clone(&link), move || watching(&root, document));
        Opened {
            view,
            link,
            messages,
        }
    }

    /// `view` of the notes on a second connection. Nothing waits for its reply. Where there is no second connection there
    /// are no notes, and the code is shown all the same.
    fn of_the_notes(view: View, root: &Path) -> Option<Opened> {
        let link = watching(root, NOTES).ok()?;
        Some(Opened::read(view, link, root, NOTES))
    }
}

/// A view that is about to open, with `show` to add. Its keys do what `own`, the person's own file,
/// says, and what the built-in mapping says when there is none.
///
/// A file with a fault, or one that cannot be read, is set aside for the built-in mapping. The
/// status row then says why until the first key, such as `keys.toml, line 7: no action named moov`.
pub fn view_with_the_mapping(show: Option<String>, own: Option<Result<String, String>>) -> View {
    let (mapping, notice) = mapping_of(own);
    let view = View::opening(show, Box::new(GrammarColors::new()), mapping);
    with_the_notice(notice, view.with_local_time(local_time()))
}

/// The view of the notes with the same keys. A fault in the person's file is said over the code, and not here again.
fn notes_with_the_mapping(own: Option<Result<String, String>>) -> View {
    let (mapping, _) = mapping_of(own);
    let view = View::opening_the_notes(Box::new(GrammarColors::new()), mapping);
    view.with_local_time(local_time())
}

/// What the keys do, and what is wrong with the person's `own` file, if anything.
fn mapping_of(own: Option<Result<String, String>>) -> (Mapping, Option<String>) {
    match own.transpose() {
        Ok(text) => mapping_at_start(text.as_deref()),
        Err(why) => (default_mapping(), Some(why)),
    }
}

fn with_the_notice(notice: Option<String>, view: View) -> View {
    match notice {
        Some(text) => view.with_notice(text),
        None => view,
    }
}

/// Opens the window over `code`, with `notes` behind it, and runs until it is closed: the program ends with its last
/// window. `once_open` is given the document's window as soon as it is there.
fn run_the_window(
    code: Opened,
    notes: Option<Opened>,
    repository: String,
    settings: Settings,
    once_open: impl FnOnce(Entity<DocumentWindow>, &Window, &mut App) + 'static,
) {
    let coloring = color_on_a_thread(Box::new(GrammarColors::new()));
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            set_the_movement(settings.movement, cx);
            let options = window_options(&repository, cx);
            // The task must be detached: dropping it would cancel the opening.
            cx.open_window(options, move |window, cx| {
                let document = cx.new(|cx| {
                    // The person can have been in the settings of macOS meanwhile.
                    cx.observe_window_activation(window, move |_, _, cx| {
                        set_the_movement(settings.movement, cx);
                    })
                    .detach();
                    let Opened {
                        view,
                        link,
                        messages,
                    } = code;
                    let mut document = DocumentWindow::new(
                        view,
                        link,
                        messages,
                        coloring,
                        &repository,
                        window,
                        cx,
                    );
                    document.paint_in(settings.theme, cx);
                    if let Some(notes) = notes {
                        document.take_in_the_notes(
                            notes.view,
                            notes.link,
                            notes.messages,
                            window,
                            cx,
                        );
                        document.open_with_both_panes(cx);
                    }
                    document
                });
                once_open(document.clone(), window, cx);
                document
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}

/// Has everything move smoothly, or be in its place at once where `movement` or macOS asks for that.
fn set_the_movement(movement: Movement, cx: &mut App) {
    cx.set_reduce_motion(movement == Movement::None || system_motion::is_to_be_reduced());
}

/// The window: 960 by 720 pixels in the middle of the main display, titled for `repository`.
///
/// `inactive_frame_interval` is `None` so that a window that is not the active one paints at the
/// display's rate: GPUI's default of 33.3 ms showed a change up to one frame late
/// (docs/measurements/2026-12-26-missed-frame.md). The limits for low power and heat stay as GPUI
/// sets them.
fn window_options(repository: &str, cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(960.), px(720.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(title_of(repository).into()),
            ..TitlebarOptions::default()
        }),
        inactive_frame_interval: None,
        ..WindowOptions::default()
    }
}

fn cannot_measure_text() -> &'static str {
    "the measurement takes a file, the keys to the place and the keys to the next line, in a \
     repository in the system's temporary folder"
}

fn not_in_a_repository_text() -> &'static str {
    "not inside a Git repository"
}

/// What went wrong with the link, in words: the core's own text, but for no core serving and a
/// reply that did not come within the 5 seconds this program waits.
fn link_failure_text(error: &LinkError) -> String {
    match error {
        LinkError::NoCore => {
            "no core is serving this repository; start one with `sorcerer-ide serve`".to_string()
        }
        LinkError::NoAnswer => "the core did not answer within 5 seconds".to_string(),
        other => link_error_text(other),
    }
}
