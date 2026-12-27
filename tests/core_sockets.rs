//! The platform's port to the core's sockets, over real Unix sockets: the one lock, the paths,
//! and connections that are read, ended and stopped. Each test has its own temporary folder,
//! which stands for the repository and holds the sockets' folder.
#![cfg(unix)]

use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::platform::ports::core_sockets::{
    Connection, CoreSocket, CoreSockets, CoreSocketsError, Listener,
};
use tempfile::TempDir;

fn sockets_of(dir: &TempDir) -> UnixCoreSockets {
    UnixCoreSockets::in_folder(&dir.path().join("s"), dir.path())
}

/// The error of a `listen`, or `None` when it bound its socket (which is let go at once).
fn refusal(listened: Result<Box<dyn Listener>, CoreSocketsError>) -> Option<CoreSocketsError> {
    listened.err()
}

/// A moment far enough away that a test passing never reaches it.
fn soon() -> Option<Instant> {
    Some(Instant::now() + Duration::from_secs(10))
}

/// Everything the other end sends until it ends its input, or the error that came first.
fn read_to_the_end(connection: &dyn Connection, until: Option<Instant>) -> io::Result<Vec<u8>> {
    let mut all = Vec::new();
    let mut buffer = [0; 64];
    loop {
        match connection.read(&mut buffer, until)? {
            0 => return Ok(all),
            read => all.extend_from_slice(&buffer[..read]),
        }
    }
}

#[test]
fn both_sockets_share_one_lock() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let another_core = sockets_of(&dir);

    let requests = sockets.listen(CoreSocket::Requests).unwrap();
    let tools = sockets.listen(CoreSocket::Tools).unwrap();
    for socket in [CoreSocket::Requests, CoreSocket::Tools] {
        assert_eq!(
            refusal(another_core.listen(socket)),
            Some(CoreSocketsError::AlreadyServing)
        );
    }

    drop(requests);
    for socket in [CoreSocket::Requests, CoreSocket::Tools] {
        assert_eq!(
            refusal(another_core.listen(socket)),
            Some(CoreSocketsError::AlreadyServing)
        );
    }

    drop(tools);
    for socket in [CoreSocket::Requests, CoreSocket::Tools] {
        assert_eq!(refusal(another_core.listen(socket)), None);
    }
}

#[test]
fn one_socket_is_listened_on_once() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);

    let _listener = sockets.listen(CoreSocket::Requests).unwrap();

    assert_eq!(
        refusal(sockets.listen(CoreSocket::Requests)),
        Some(CoreSocketsError::AlreadyServing)
    );
    assert_eq!(sockets.connect(CoreSocket::Requests).err(), None);
}

#[test]
fn a_socket_let_go_can_be_listened_on_again() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let _tools = sockets.listen(CoreSocket::Tools).unwrap();

    drop(sockets.listen(CoreSocket::Requests).unwrap());

    assert!(!sockets.path_of(CoreSocket::Requests).exists());
    assert_eq!(
        sockets.connect(CoreSocket::Requests).err(),
        Some(CoreSocketsError::NoCore)
    );
    assert_eq!(refusal(sockets.listen(CoreSocket::Requests)), None);
}

#[test]
fn the_tools_socket_s_path_is_not_longer() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);

    let requests = sockets.path_of(CoreSocket::Requests);
    let tools = sockets.path_of(CoreSocket::Tools);

    assert_eq!(tools.extension().unwrap(), "mcp");
    assert_eq!(tools.file_stem(), requests.file_stem());
    assert_eq!(tools.parent(), requests.parent());
    assert!(tools.as_os_str().len() <= requests.as_os_str().len());
}

#[test]
fn what_was_written_is_read_after_the_other_end_closed() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener = sockets.listen(CoreSocket::Tools).unwrap();
    let (written, wait_until_written) = channel();

    let client = std::thread::scope(|scope| {
        let serving = scope.spawn(|| {
            listener.take_connections(&|connection| {
                written.send(connection.write_all(b"hello")).unwrap();
            })
        });
        let client = sockets.connect(CoreSocket::Tools);
        let wrote = wait_until_written.recv_timeout(Duration::from_secs(10));
        listener.stop();
        assert_eq!(serving.join().unwrap(), Ok(()));
        wrote.unwrap().unwrap();
        client.unwrap()
    });

    let mut buffer = [0; 64];
    let read = client.read(&mut buffer, soon()).unwrap();
    assert_eq!(&buffer[..read], b"hello");
    assert_eq!(client.read(&mut buffer, soon()).unwrap(), 0);
}

#[test]
fn what_a_client_wrote_is_read_after_it_has_gone() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener = sockets.listen(CoreSocket::Tools).unwrap();
    let client = sockets.connect(CoreSocket::Tools).unwrap();
    client.write_all(b"hello").unwrap();
    drop(client);
    let (read, wait_until_read) = channel();

    let (served, line) = std::thread::scope(|scope| {
        let serving = scope.spawn(|| {
            listener.take_connections(&|connection| {
                read.send(read_to_the_end(connection, soon())).unwrap();
            })
        });
        let line = wait_until_read.recv_timeout(Duration::from_secs(10));
        listener.stop();
        (serving.join().unwrap(), line)
    });

    assert_eq!(served, Ok(()));
    assert_eq!(line.unwrap().unwrap(), b"hello");
}

#[test]
fn a_read_past_its_moment_is_timed_out() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let _listener = sockets.listen(CoreSocket::Tools).unwrap();
    let client = sockets.connect(CoreSocket::Tools).unwrap();
    let mut buffer = [0; 64];

    let already_past = client.read(&mut buffer, Some(Instant::now()));
    let past_while_waiting =
        client.read(&mut buffer, Some(Instant::now() + Duration::from_millis(5)));

    assert_eq!(already_past.unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert_eq!(
        past_while_waiting.unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
}

#[test]
fn stop_before_taking_ends_at_once() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener = sockets.listen(CoreSocket::Tools).unwrap();

    listener.stop();

    assert_eq!(listener.take_connections(&|_| {}), Ok(()));
}

#[test]
fn stop_ends_an_idle_connection() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener = sockets.listen(CoreSocket::Tools).unwrap();
    let (taken, wait_until_taken) = channel();
    let (ended, how_it_ended) = channel();

    let (served, _client) = std::thread::scope(|scope| {
        let serving = scope.spawn(|| {
            listener.take_connections(&|connection| {
                taken.send(()).unwrap();
                ended.send(connection.read(&mut [0; 64], None)).unwrap();
            })
        });
        let client = sockets.connect(CoreSocket::Tools);
        let was_taken = wait_until_taken.recv_timeout(Duration::from_secs(10));
        listener.stop();
        was_taken.unwrap();
        (serving.join().unwrap(), client.unwrap())
    });

    assert_eq!(served, Ok(()));
    assert_eq!(how_it_ended.try_recv().unwrap().unwrap(), 0);
}

/// A core that takes connections from `listener` and answers `name` to anything a client asks.
///
/// It runs on a thread of its own and not in a scope, so that a `stop` that does not end it fails
/// the test at a deadline: a scope would wait for it for ever. What `take_connections` returned is
/// sent once the thread has let its share of `listener` go.
fn answer_with(
    name: &'static [u8],
    listener: &Arc<dyn Listener>,
) -> Receiver<Result<(), CoreSocketsError>> {
    let listener = Arc::clone(listener);
    let (ended, how_it_ended) = channel();
    std::thread::spawn(move || {
        let served = listener.take_connections(&|connection| {
            let _ = read_to_the_end(connection, soon());
            let _ = connection.write_all(name);
        });
        drop(listener);
        let _ = ended.send(served);
    });
    how_it_ended
}

#[test]
fn stop_ends_the_taking_when_the_socket_s_file_is_gone() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener: Arc<dyn Listener> = sockets.listen(CoreSocket::Tools).unwrap().into();
    let served = answer_with(b"the first core", &listener);
    // Once this is answered, the core is taking connections.
    assert_eq!(ask(&sockets, b"hello").unwrap(), b"the first core");

    std::fs::remove_file(sockets.path_of(CoreSocket::Tools)).unwrap();
    listener.stop();

    assert_eq!(served.recv_timeout(Duration::from_secs(10)), Ok(Ok(())));

    // The next core takes the lock, and its clients reach it and not the one that stopped.
    drop(listener);
    let next_core = sockets_of(&dir);
    let listener: Arc<dyn Listener> = next_core.listen(CoreSocket::Tools).unwrap().into();
    let served = answer_with(b"the next core", &listener);
    let answer = ask(&next_core, b"hello");
    listener.stop();
    assert_eq!(answer.unwrap(), b"the next core");
    assert_eq!(served.recv_timeout(Duration::from_secs(10)), Ok(Ok(())));
}

#[test]
fn a_client_of_a_core_that_has_stopped_is_not_left_waiting() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener: Arc<dyn Listener> = sockets.listen(CoreSocket::Tools).unwrap().into();
    let served = answer_with(b"the core", &listener);
    assert_eq!(ask(&sockets, b"hello").unwrap(), b"the core");

    listener.stop();
    assert_eq!(served.recv_timeout(Duration::from_secs(10)), Ok(Ok(())));

    // The listener is not dropped yet, so the socket's file is still there.
    match sockets.connect(CoreSocket::Tools) {
        Err(error) => assert_eq!(error, CoreSocketsError::NoCore),
        Ok(client) => match client.read(&mut [0; 64], soon()) {
            Ok(read) => assert_eq!(read, 0),
            Err(error) => assert_eq!(error.kind(), io::ErrorKind::ConnectionReset),
        },
    }
}

#[test]
fn a_second_stop_changes_nothing() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener: Arc<dyn Listener> = sockets.listen(CoreSocket::Tools).unwrap().into();
    let served = answer_with(b"the core", &listener);
    assert_eq!(ask(&sockets, b"hello").unwrap(), b"the core");

    listener.stop();
    listener.stop();

    assert_eq!(served.recv_timeout(Duration::from_secs(10)), Ok(Ok(())));
    listener.stop();
    assert_eq!(listener.take_connections(&|_| {}), Ok(()));
}

#[test]
fn a_panic_closes_that_connection_and_not_the_listening() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener = sockets.listen(CoreSocket::Tools).unwrap();

    // The panic's message on standard error is expected: it is the fault this test plays.
    let (served, faulty, next) = std::thread::scope(|scope| {
        let serving = scope.spawn(|| {
            listener.take_connections(&|connection| {
                let asked = read_to_the_end(connection, soon()).unwrap_or_default();
                assert_ne!(asked, b"panic", "the fault this test plays");
                let _ = connection.write_all(&asked);
            })
        });
        let faulty = ask(&sockets, b"panic");
        let next = ask(&sockets, b"hello");
        listener.stop();
        (serving.join(), faulty, next)
    });

    assert_eq!(faulty.unwrap(), b"");
    assert_eq!(next.unwrap(), b"hello");
    // The panic is not lost: it reaches the caller once every connection has finished.
    assert!(served.is_err());
}

#[test]
fn end_writing_leaves_reading_open() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener = sockets.listen(CoreSocket::Tools).unwrap();

    let (served, answer) = std::thread::scope(|scope| {
        let serving = scope.spawn(|| {
            listener.take_connections(&|connection| {
                let asked = read_to_the_end(connection, soon()).unwrap_or_default();
                let _ = connection.write_all(&[b"you said ", asked.as_slice()].concat());
            })
        });
        let answer = ask(&sockets, b"hello");
        listener.stop();
        (serving.join().unwrap(), answer)
    });

    assert_eq!(served, Ok(()));
    assert_eq!(answer.unwrap(), b"you said hello");
}

/// More than any system keeps for a client that does not read.
const TOO_MUCH_TO_HOLD: usize = 8 * 1024 * 1024;

#[test]
fn a_client_that_does_not_read_its_reply_does_not_hold_up_a_stop() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener = sockets.listen(CoreSocket::Requests).unwrap();
    let (writing, started) = channel();
    let (ended, wrote) = channel();

    let served = std::thread::scope(|scope| {
        let serving = scope.spawn(|| {
            listener.take_connections(&|connection| {
                let _ = writing.send(());
                let _ = ended.send(connection.write_all(&vec![b'x'; TOO_MUCH_TO_HOLD]));
            })
        });
        let idle = sockets.connect(CoreSocket::Requests);
        let writing = started.recv_timeout(Duration::from_secs(10));
        let stopping = Instant::now();
        listener.stop();
        let served = serving.join().unwrap();
        (idle.is_ok(), writing, served, stopping.elapsed())
    });

    let (connected, writing, served, took) = served;
    assert!(connected);
    assert_eq!(writing, Ok(()));
    assert_eq!(served, Ok(()));
    assert!(wrote.recv().unwrap().is_err());
    // A write alone would wait 30 seconds for the client.
    assert!(took < Duration::from_secs(15), "{took:?}");
}

#[test]
fn close_ends_a_read_and_a_write_that_wait() {
    let dir = TempDir::new().unwrap();
    let sockets = sockets_of(&dir);
    let listener = sockets.listen(CoreSocket::Requests).unwrap();
    let (gave, given) = channel();

    let (read, served) = std::thread::scope(|scope| {
        let serving = scope.spawn(|| {
            listener.take_connections(&|connection| {
                // The client has connected once it can write: a `connect` is refused where the other
                // end closes in the middle of it.
                let _ = connection.read(&mut [0; 64], None);
                std::thread::scope(|both| {
                    let reading = both.spawn(|| connection.read(&mut [0; 64], None));
                    connection.close();
                    let written = connection.write_all(b"too late");
                    let _ = gave.send((reading.join().unwrap().ok(), written.is_err()));
                });
            })
        });
        let read = sockets.connect(CoreSocket::Requests).map(|client| {
            client.write_all(b"here").ok()?;
            read_to_the_end(&*client, soon()).ok()
        });
        listener.stop();
        (read, serving.join().unwrap())
    });

    assert_eq!(served, Ok(()));
    assert_eq!(given.recv().unwrap(), (Some(0), true));
    assert_eq!(read, Ok(Some(Vec::new())));
}

/// Writes `question`, ends the writing, and reads what comes back.
fn ask(sockets: &UnixCoreSockets, question: &[u8]) -> io::Result<Vec<u8>> {
    let connection: Arc<dyn Connection> = sockets
        .connect(CoreSocket::Tools)
        .map_err(|error| io::Error::other(format!("{error:?}")))?;
    connection.write_all(question)?;
    connection.end_writing();
    read_to_the_end(&*connection, soon())
}
