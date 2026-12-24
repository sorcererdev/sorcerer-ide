//! The unix socket link adapter: the link port of the protocol feature, as the running core uses
//! it. One connection carries one request and its reply, each one JSON object on one line; the
//! core answers each connection in its own thread.
//!
//! On a system without Unix sockets every call gives `NotOnThisSystem`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::protocol::internals::ports::link::Link;
use crate::protocol::messages::{LinkError, Reply, Request};

/// The real link of the core for one repository: its socket's folder and the repository's root,
/// whose path names the socket. It holds no feature logic: it carries lines, and `answer` decides
/// what each request gets.
#[derive(Debug)]
pub struct UnixSocketLink {
    folder: PathBuf,
    root: PathBuf,
}

impl UnixSocketLink {
    /// The link of the core for the repository at `root`, in the folder [`socket_path`] names.
    /// The root is made canonical first, so that `/var/work` and `/private/var/work` (one folder
    /// on macOS) find the same core. Nothing is opened until `serve` or `send` is called.
    pub fn for_root(root: &Path) -> UnixSocketLink {
        UnixSocketLink::in_folder(&socket_folder(), &canonical(root))
    }

    /// The link of the core for the repository at `root`, with its socket in `folder`. The root
    /// is used as given.
    pub fn in_folder(folder: &Path, root: &Path) -> UnixSocketLink {
        UnixSocketLink {
            folder: folder.to_path_buf(),
            root: root.to_path_buf(),
        }
    }
}

/// The longest path a Unix socket can have, in bytes: the system keeps it in 104 bytes, the last
/// of which ends the string.
const LONGEST_SOCKET_PATH: usize = 103;

/// How long each end waits for the other's whole line: a client for its reply, the core for the
/// request on a connection it has taken.
const LINE_WAIT: Duration = Duration::from_secs(30);

/// The most a request line may hold, 16 MiB. A client that sends more with no line end gets the
/// refusal `bad_message`.
const LONGEST_REQUEST: u64 = 16 * 1024 * 1024;

/// Where the core for the repository at `root` has its socket.
///
/// The folder is `sorcerer-ide` under the system's runtime folder (`XDG_RUNTIME_DIR`) when there
/// is one, else `sorcerer-ide-<user>` under the temporary folder, with the user from `USER` or
/// `unknown`. The file is named as [`socket_path_in`] says, from the canonical root. A path under
/// the repository itself could pass the 103 bytes a socket path may have.
///
/// For user `dev` with no runtime folder and a temporary folder of `/tmp`, the root
/// `/work/ide` has its socket at `/tmp/sorcerer-ide-dev/<16 hex digits>.sock`.
pub fn socket_path(root: &Path) -> PathBuf {
    socket_path_in(&socket_folder(), &canonical(root))
}

/// The socket in `folder` of the core for the repository at `root`: the first 16 hex digits of
/// the BLAKE3 hash of the root's path, then `.sock`.
pub fn socket_path_in(folder: &Path, root: &Path) -> PathBuf {
    folder.join(format!("{}.sock", name_of(root)))
}

fn socket_folder() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(runtime) if !runtime.is_empty() => PathBuf::from(runtime).join("sorcerer-ide"),
        _ => std::env::temp_dir().join(format!("sorcerer-ide-{}", user())),
    }
}

fn user() -> String {
    std::env::var("USER").unwrap_or_else(|_| "unknown".to_string())
}

fn canonical(root: &Path) -> PathBuf {
    std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

/// The name a repository's socket and lock file share, without the extension.
fn name_of(root: &Path) -> String {
    let digits = blake3::hash(root.as_os_str().as_encoded_bytes()).to_hex();
    digits[..16].to_string()
}

#[cfg(unix)]
impl Link for UnixSocketLink {
    fn serve(&self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError> {
        on_unix::serve(&self.folder, &self.root, answer)
    }

    fn send(&self, request: &Request) -> Result<Reply, LinkError> {
        on_unix::send(&self.folder, &self.root, request)
    }
}

#[cfg(not(unix))]
impl Link for UnixSocketLink {
    fn serve(&self, _answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError> {
        Err(LinkError::NotOnThisSystem)
    }

    fn send(&self, _request: &Request) -> Result<Reply, LinkError> {
        Err(LinkError::NotOnThisSystem)
    }
}

#[cfg(unix)]
mod on_unix {
    use std::collections::HashMap;
    use std::fs::{self, DirBuilder, File, Metadata, OpenOptions, Permissions, TryLockError};
    use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
    use std::net::Shutdown;
    use std::os::unix::fs::{
        DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt,
    };
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use serde::Serialize;

    use super::{LINE_WAIT, LONGEST_REQUEST, LONGEST_SOCKET_PATH, name_of, socket_path_in};
    use crate::protocol::messages::{LinkError, Reply, Request, WireRefusal};

    /// How many probe files this process has made, so each has a name of its own.
    static PROBES: AtomicU64 = AtomicU64::new(0);

    /// Serves on the socket in `folder` of the repository at `root` until a reply ends serving.
    ///
    /// The folder is made, or found, only the user's (see `open_the_folder`). The lock file of
    /// the repository is then locked for as long as `serve` runs: if another core holds it, that
    /// core is serving and the answer is `AlreadyServing`. Holding it, any socket file is left
    /// over from a core that ended, and is removed. Then the socket is bound and every connection
    /// is answered in its own thread. Once all have finished, the socket file is removed, the
    /// lock let go, and `serve` returns `Ok(())`.
    pub(super) fn serve(
        folder: &Path,
        root: &Path,
        answer: &(dyn Fn(Request) -> Reply + Sync),
    ) -> Result<(), LinkError> {
        let socket = Socket::in_folder(folder, root)?;
        socket.make_the_folder()?;
        let lock = socket.take_the_lock(socket.open_the_folder()?)?;
        socket.remove_a_left_over_socket()?;
        let listener = socket.bind()?;
        let served = socket.answer_until_stopped(listener, answer);
        socket.remove();
        drop(lock);
        served
    }

    /// Sends `request` to the core serving the repository at `root` and waits for its reply, at
    /// most 30 seconds in all.
    ///
    /// No folder, no socket, or a socket nobody answers is `NoCore`, and so is a core that closes
    /// the connection before the request is written. No reply in 30 seconds is `NoAnswer`. A core
    /// that closes the connection after the request is written, with no reply, is `Broken`: the
    /// request may have been done. A folder that is not only the user's is refused before
    /// anything is sent.
    pub(super) fn send(folder: &Path, root: &Path, request: &Request) -> Result<Reply, LinkError> {
        let socket = Socket::in_folder(folder, root)?;
        socket.open_the_folder()?;
        let stream = socket.connect()?;
        socket.write_request(&stream, request)?;
        socket.read_reply(&stream)
    }

    /// The paths of one repository's socket and lock file, the socket's known to fit the 103
    /// bytes a socket path may have.
    struct Socket {
        folder: PathBuf,
        /// The name the socket, the lock file and the probes share, from the root's path.
        name: String,
        path: PathBuf,
        lock: PathBuf,
    }

    impl Socket {
        fn in_folder(folder: &Path, root: &Path) -> Result<Socket, LinkError> {
            let path = socket_path_in(folder, root);
            if path.as_os_str().len() > LONGEST_SOCKET_PATH {
                return Err(LinkError::Broken(too_long_text(&path)));
            }
            let name = name_of(root);
            Ok(Socket {
                folder: folder.to_path_buf(),
                lock: folder.join(format!("{name}.lock")),
                name,
                path,
            })
        }

        fn make_the_folder(&self) -> Result<(), LinkError> {
            match DirBuilder::new().mode(0o700).create(&self.folder) {
                Err(error) if error.kind() != ErrorKind::AlreadyExists => {
                    Err(broken_at(&self.folder, &error))
                }
                _ => Ok(()),
            }
        }

        /// The repository's lock file, once the folder is known to be only the user's. With no
        /// folder there is no core: `NoCore`.
        ///
        /// The folder must be a folder, not a link to one, with mode 0700, and it must belong to
        /// the user this process runs as. Without libc that user is found as the owner of a
        /// probe file made here and now (`our_user`). The lock file must be a plain file of the
        /// same user. A folder another user made first is refused however its mode reads, and
        /// the checks are made on opened handles, so loosening the mode between two looks wins
        /// nothing. Any failure is `Broken`, with the reason.
        fn open_the_folder(&self) -> Result<File, LinkError> {
            let folder = self.the_folder()?;
            let ours = self.our_user()?;
            if folder.uid() != ours {
                return Err(LinkError::Broken(not_ours_text(&self.folder)));
            }
            self.open_the_lock_file(ours)
        }

        /// What the folder is, read from an opened handle that is known to be the folder at the
        /// path and not a link: the two looks find the same file. Refused unless it is a folder
        /// with mode 0700.
        fn the_folder(&self) -> Result<Metadata, LinkError> {
            let by_path =
                fs::symlink_metadata(&self.folder).map_err(|error| match error.kind() {
                    ErrorKind::NotFound => LinkError::NoCore,
                    _ => broken_at(&self.folder, &error),
                })?;
            let by_handle = File::open(&self.folder)
                .and_then(|folder| folder.metadata())
                .map_err(|error| match error.kind() {
                    ErrorKind::PermissionDenied => LinkError::Broken(not_ours_text(&self.folder)),
                    _ => broken_at(&self.folder, &error),
                })?;
            let one_file = by_path.dev() == by_handle.dev() && by_path.ino() == by_handle.ino();
            let mode = by_handle.permissions().mode() & 0o777;
            if !one_file || !by_handle.is_dir() || mode != 0o700 {
                return Err(LinkError::Broken(folder_mode_text(&self.folder, mode)));
            }
            Ok(by_handle)
        }

        /// The user this process runs as: the owner of a probe file it makes in the folder, with
        /// `create_new`, which never opens a file that is there already and never follows a
        /// link, and then removes. A file of another name is tried when one is in the way, at
        /// most 100. A folder the user cannot write to is not theirs.
        fn our_user(&self) -> Result<u32, LinkError> {
            for _ in 0..100 {
                let probe = self.next_probe();
                let made = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&probe);
                match made {
                    Ok(file) => {
                        let owner = file.metadata().map(|found| found.uid());
                        // Best effort: a probe left behind is only litter, and harmless.
                        let _ = fs::remove_file(&probe);
                        return owner.map_err(|error| broken_at(&probe, &error));
                    }
                    Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                    Err(_) => return Err(LinkError::Broken(not_ours_text(&self.folder))),
                }
            }
            Err(LinkError::Broken(not_ours_text(&self.folder)))
        }

        /// A probe's path no other probe of this process has used: `<name>.probe-<process>-<n>`.
        fn next_probe(&self) -> PathBuf {
            let number = PROBES.fetch_add(1, Ordering::Relaxed);
            let name = format!("{}.probe-{}-{number}", self.name, std::process::id());
            self.folder.join(name)
        }

        /// The lock file, made if it is not there, refused unless it is a plain file, not a
        /// link, of the user `ours`.
        fn open_the_lock_file(&self, ours: u32) -> Result<File, LinkError> {
            let a_link = fs::symlink_metadata(&self.lock).is_ok_and(|found| !found.is_file());
            if a_link {
                return Err(LinkError::Broken(lock_file_text(&self.lock)));
            }
            let lock = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .open(&self.lock)
                .map_err(|_| LinkError::Broken(not_ours_text(&self.folder)))?;
            let found = lock
                .metadata()
                .map_err(|error| broken_at(&self.lock, &error))?;
            if !found.is_file() || found.uid() != ours {
                return Err(LinkError::Broken(lock_file_text(&self.lock)));
            }
            Ok(lock)
        }

        fn take_the_lock(&self, lock: File) -> Result<File, LinkError> {
            match lock.try_lock() {
                Ok(()) => Ok(lock),
                Err(TryLockError::WouldBlock) => Err(LinkError::AlreadyServing),
                Err(TryLockError::Error(error)) => Err(broken_at(&self.lock, &error)),
            }
        }

        fn remove_a_left_over_socket(&self) -> Result<(), LinkError> {
            match fs::remove_file(&self.path) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(self.broken(&error)),
                _ => Ok(()),
            }
        }

        /// The listener on the socket, which is made only the user's (mode 0600). The folder is
        /// only theirs already; this keeps it so should the folder's mode ever be loosened.
        fn bind(&self) -> Result<UnixListener, LinkError> {
            let listener = UnixListener::bind(&self.path).map_err(|error| self.broken(&error))?;
            fs::set_permissions(&self.path, Permissions::from_mode(0o600))
                .map_err(|error| self.broken(&error))?;
            Ok(listener)
        }

        /// Takes connections, each answered in its own thread, until one of them has sent a
        /// reply that ends serving. That thread stops every open connection and then connects
        /// once itself, so that the loop, waiting for the next connection, wakes and ends.
        ///
        /// The wake-up connect cannot wait for ever. It waits only when the listener has no room
        /// for another connection, and then the loop is not waiting: it takes the next one at
        /// once and ends. The listener is closed before the threads are joined, which ends such a
        /// connect.
        fn answer_until_stopped(
            &self,
            listener: UnixListener,
            answer: &(dyn Fn(Request) -> Reply + Sync),
        ) -> Result<(), LinkError> {
            let connections = Connections::default();
            std::thread::scope(|scope| {
                let ended = loop {
                    let connection = match self.next_connection(&listener) {
                        Ok(connection) => connection,
                        Err(error) => break Err(error),
                    };
                    match connections.take(&connection) {
                        Taken::Kept(number) => {
                            let connections = &connections;
                            scope.spawn(move || {
                                self.answer_one(connection, answer, connections);
                                connections.forget(number);
                            });
                        }
                        Taken::NotKept => {}
                        Taken::Stopping => break Ok(()),
                    }
                };
                connections.stop();
                drop(listener);
                ended
            })
        }

        /// The next connection, past any failure worth trying again.
        fn next_connection(&self, listener: &UnixListener) -> Result<UnixStream, LinkError> {
            loop {
                match listener.accept() {
                    Ok((connection, _)) => return Ok(connection),
                    Err(error) if worth_trying_again(&error) => std::thread::yield_now(),
                    Err(error) => return Err(self.broken(&error)),
                }
            }
        }

        fn answer_one(
            &self,
            connection: UnixStream,
            answer: &(dyn Fn(Request) -> Reply + Sync),
            connections: &Connections,
        ) {
            let Some(reply) = reply_to_the_request(&connection, answer) else {
                return;
            };
            // The client may have given up waiting; there is nobody to tell then.
            let _ = write_line(&connection, &reply);
            if reply.ends_serving() {
                connections.stop();
                self.wake_the_loop();
            }
        }

        fn wake_the_loop(&self) {
            // If the connect fails the loop has already ended, which is all the call is for.
            let _ = UnixStream::connect(&self.path);
        }

        fn remove(&self) {
            // Gone already is as good as removed: there is nothing to report either way.
            let _ = fs::remove_file(&self.path);
        }

        /// A connection to the core. No file, a file that is not a socket (left over, as
        /// `serve` would find it) or a socket nobody listens on is `NoCore`.
        fn connect(&self) -> Result<UnixStream, LinkError> {
            if self.is_not_a_socket() {
                return Err(LinkError::NoCore);
            }
            let stream = UnixStream::connect(&self.path).map_err(|error| match error.kind() {
                ErrorKind::NotFound | ErrorKind::ConnectionRefused => LinkError::NoCore,
                _ => self.broken(&error),
            })?;
            stream
                .set_write_timeout(Some(LINE_WAIT))
                .map_err(|error| match error.kind() {
                    // macOS refuses a timeout on a connection the core has already closed: it
                    // closed before anything was sent.
                    ErrorKind::InvalidInput => LinkError::NoCore,
                    _ => self.broken(&error),
                })?;
            Ok(stream)
        }

        fn is_not_a_socket(&self) -> bool {
            // A connect to a plain file fails with an error the standard library does not name
            // (ENOTSOCK), so the file's type is looked at first.
            fs::symlink_metadata(&self.path).is_ok_and(|metadata| !metadata.file_type().is_socket())
        }

        fn write_request(&self, stream: &UnixStream, request: &Request) -> Result<(), LinkError> {
            write_line(stream, request).map_err(|error| match error.kind() {
                // The core closed the connection before reading: it is stopping, or stopped.
                ErrorKind::BrokenPipe | ErrorKind::ConnectionReset | ErrorKind::NotConnected => {
                    LinkError::NoCore
                }
                ErrorKind::WouldBlock | ErrorKind::TimedOut => LinkError::NoAnswer,
                _ => self.broken(&error),
            })
        }

        /// The reply on `stream`, read within 30 seconds in all.
        fn read_reply(&self, stream: &UnixStream) -> Result<Reply, LinkError> {
            let mut line = Vec::new();
            let mut reader = BufReader::new(Deadline::after(stream, LINE_WAIT));
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => Err(LinkError::Broken(closed_without_a_reply_text())),
                Ok(_) => serde_json::from_slice(&line)
                    .map_err(|error| LinkError::Broken(bad_reply_text(&error))),
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    Err(LinkError::NoAnswer)
                }
                Err(error) if error.kind() == ErrorKind::ConnectionReset => {
                    Err(LinkError::Broken(closed_without_a_reply_text()))
                }
                Err(error) => Err(self.broken(&error)),
            }
        }

        fn broken(&self, error: &io::Error) -> LinkError {
            broken_at(&self.path, error)
        }
    }

    /// Whether a failed `accept` is worth trying again rather than ending `serve`: a client that
    /// gave up while being taken, a signal, or no file handle free for now. The last two are
    /// ENFILE (23) and EMFILE (24), the same numbers on Linux and macOS, which the standard
    /// library does not name.
    fn worth_trying_again(error: &io::Error) -> bool {
        matches!(
            error.kind(),
            ErrorKind::ConnectionAborted | ErrorKind::Interrupted
        ) || matches!(error.raw_os_error(), Some(23 | 24))
    }

    /// The connections being answered, each kept by a second handle so that `stop` can end it,
    /// and whether serving is stopping. One lock covers both, so a connection taken as serving
    /// stops is either ended by `stop` or not answered at all.
    #[derive(Default)]
    struct Connections {
        open: Mutex<Open>,
    }

    #[derive(Default)]
    struct Open {
        stopping: bool,
        next: u64,
        handles: HashMap<u64, UnixStream>,
    }

    /// What became of a connection `Connections::take` was given.
    enum Taken {
        /// To be answered; its number is given back to `forget` once it is.
        Kept(u64),
        /// No second handle could be made (no file handle free), so it is dropped unanswered.
        NotKept,
        /// Serving is stopping, so it is dropped unanswered.
        Stopping,
    }

    impl Connections {
        fn take(&self, connection: &UnixStream) -> Taken {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            if open.stopping {
                return Taken::Stopping;
            }
            let Ok(handle) = connection.try_clone() else {
                return Taken::NotKept;
            };
            let number = open.next;
            open.next += 1;
            open.handles.insert(number, handle);
            Taken::Kept(number)
        }

        fn forget(&self, number: u64) {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.handles.remove(&number);
        }

        /// Marks serving as stopping and ends the reading side of every open connection: a
        /// thread waiting for its request reads the end of it at once and finishes. A thread
        /// already answering still writes its reply.
        fn stop(&self) {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.stopping = true;
            for handle in open.handles.values() {
                // Already closed by the client is as good as ended.
                let _ = handle.shutdown(Shutdown::Read);
            }
        }
    }

    /// The reply to the one request on `connection`, or `None` when the client closed it, or
    /// sent no whole line in 30 seconds, so there is nobody to reply to. A line that is not a
    /// request, or 16 MiB with no line end, gets the refusal `bad_message`.
    fn reply_to_the_request(
        connection: &UnixStream,
        answer: &(dyn Fn(Request) -> Reply + Sync),
    ) -> Option<Reply> {
        connection.set_write_timeout(Some(LINE_WAIT)).ok()?;
        match request_line(connection) {
            Line::Whole(line) => Some(match serde_json::from_slice::<Request>(&line) {
                Ok(request) => answer(request),
                Err(error) => bad_message(&error.to_string()),
            }),
            Line::TooLong => Some(bad_message(&too_long_request_text())),
            Line::Nothing => None,
        }
    }

    /// What a client sent on a connection.
    enum Line {
        Whole(Vec<u8>),
        TooLong,
        Nothing,
    }

    fn request_line(connection: &UnixStream) -> Line {
        let mut line = Vec::new();
        let limited = Deadline::after(connection, LINE_WAIT).take(LONGEST_REQUEST);
        match BufReader::new(limited).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => Line::Nothing,
            Ok(read) if read as u64 == LONGEST_REQUEST && !line.ends_with(b"\n") => Line::TooLong,
            Ok(_) => Line::Whole(line),
        }
    }

    /// Reads from a stream until a moment fixed when it is made: each read waits only for the
    /// time left, so a client sending one byte at a time cannot stretch the wait.
    struct Deadline<'a> {
        stream: &'a UnixStream,
        until: Instant,
    }

    impl<'a> Deadline<'a> {
        fn after(stream: &'a UnixStream, wait: Duration) -> Deadline<'a> {
            Deadline {
                stream,
                until: Instant::now() + wait,
            }
        }
    }

    impl Read for Deadline<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let left = self.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            match self.stream.set_read_timeout(Some(left)) {
                Ok(()) => {}
                // macOS refuses a timeout on a connection the other end has closed. The read
                // below then gives what is left, or the end, without waiting.
                Err(error) if error.kind() == ErrorKind::InvalidInput => {}
                Err(error) => return Err(error),
            }
            let mut stream = self.stream;
            stream.read(buffer)
        }
    }

    fn bad_message(problem: &str) -> Reply {
        Reply::Refused(WireRefusal {
            reason: "bad_message".to_string(),
            text: format!("The message is not a request: {problem}."),
            now: None,
            files: Vec::new(),
        })
    }

    /// Writes `message` as one JSON object on one line.
    fn write_line(stream: &UnixStream, message: &impl Serialize) -> io::Result<()> {
        let mut line = serde_json::to_string(message)?;
        line.push('\n');
        let mut stream = stream;
        stream.write_all(line.as_bytes())
    }

    fn broken_at(path: &Path, error: &io::Error) -> LinkError {
        LinkError::Broken(format!("{}: {error}", path.display()))
    }

    fn too_long_text(path: &Path) -> String {
        format!(
            "socket path too long: {} has {} bytes and at most {LONGEST_SOCKET_PATH} fit",
            path.display(),
            path.as_os_str().len()
        )
    }

    fn folder_mode_text(folder: &Path, mode: u32) -> String {
        format!(
            "the socket's folder {} must be a folder with mode 0700, only its user's; it has mode {mode:04o}",
            folder.display()
        )
    }

    fn not_ours_text(folder: &Path) -> String {
        format!(
            "the socket's folder {} belongs to someone else or cannot be written",
            folder.display()
        )
    }

    fn lock_file_text(lock: &Path) -> String {
        format!(
            "the socket's lock file {} must be a plain file of this user's, not a link",
            lock.display()
        )
    }

    fn too_long_request_text() -> String {
        format!("it has {LONGEST_REQUEST} bytes and no line end, and at most that fit")
    }

    fn closed_without_a_reply_text() -> String {
        "the core closed the connection without a reply".to_string()
    }

    fn bad_reply_text(error: &serde_json::Error) -> String {
        format!("the core's reply is not a reply: {error}")
    }
}
