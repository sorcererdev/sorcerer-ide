//! The Unix core sockets: the core sockets port over Unix sockets, as the running core uses it.
//!
//! The sockets of one repository, their lock file and the folder that holds them are found from
//! the repository's root. The folder is only its user's, which is checked before anything in it is
//! used. On a system without Unix sockets every call gives `NotOnThisSystem`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::platform::ports::core_sockets::{
    Connection, CoreSocket, CoreSockets, CoreSocketsError, Listener,
};

/// The sockets of the core for one repository: their folder, and the repository's root, whose
/// path names their files.
///
/// Listeners made from one value share the repository's lock; those of another value, in this
/// process or another, are refused while it is held.
#[derive(Debug)]
pub struct UnixCoreSockets {
    folder: PathBuf,
    root: PathBuf,
    #[cfg(unix)]
    lock: on_unix::SharedLock,
}

impl UnixCoreSockets {
    /// The sockets of the core for the repository at `root`, in the system's folder for them.
    /// The root is made canonical first, so that `/var/work` and `/private/var/work` (one folder
    /// on macOS) find the same core. Nothing is opened until `listen` or `connect` is called.
    ///
    /// The folder is `sorcerer-ide` under the system's runtime folder (`XDG_RUNTIME_DIR`) when
    /// there is one, else `sorcerer-ide-<user>` under the temporary folder, with the user from
    /// `USER` or `unknown`. A path under the repository itself could pass the 103 bytes a socket
    /// path may have.
    ///
    /// For user `dev` with no runtime folder and a temporary folder of `/tmp`, the core for the
    /// root `/work/ide` has its sockets at `/tmp/sorcerer-ide-dev/<16 hex digits>.sock` and
    /// `/tmp/sorcerer-ide-dev/<16 hex digits>.mcp`.
    pub fn for_root(root: &Path) -> UnixCoreSockets {
        UnixCoreSockets::in_folder(&socket_folder(), &canonical(root))
    }

    /// The sockets of the core for the repository at `root`, in `folder`. The root is used as
    /// given. For tests: each keeps its sockets in its own temporary folder.
    pub fn in_folder(folder: &Path, root: &Path) -> UnixCoreSockets {
        UnixCoreSockets {
            folder: folder.to_path_buf(),
            root: root.to_path_buf(),
            #[cfg(unix)]
            lock: on_unix::SharedLock::default(),
        }
    }

    /// Where `socket` is, whether or not a core listens on it: the first 16 hex digits of the
    /// BLAKE3 hash of the root's path, then `.sock` for the requests or `.mcp` for the tools. The
    /// second is one byte shorter, so where the first fits the second does too.
    pub fn path_of(&self, socket: CoreSocket) -> PathBuf {
        let extension = match socket {
            CoreSocket::Requests => "sock",
            CoreSocket::Tools => "mcp",
        };
        self.folder.join(format!("{}.{extension}", self.name()))
    }

    /// The name a repository's sockets and lock file share, without the extension.
    fn name(&self) -> String {
        let digits = blake3::hash(self.root.as_os_str().as_encoded_bytes()).to_hex();
        digits[..16].to_string()
    }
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

#[cfg(unix)]
impl CoreSockets for UnixCoreSockets {
    fn listen(&self, socket: CoreSocket) -> Result<Box<dyn Listener>, CoreSocketsError> {
        Ok(Box::new(on_unix::listen(self, socket)?))
    }

    fn connect(&self, socket: CoreSocket) -> Result<Arc<dyn Connection>, CoreSocketsError> {
        Ok(Arc::new(on_unix::connect(self, socket)?))
    }
}

#[cfg(not(unix))]
impl CoreSockets for UnixCoreSockets {
    fn listen(&self, _socket: CoreSocket) -> Result<Box<dyn Listener>, CoreSocketsError> {
        Err(CoreSocketsError::NotOnThisSystem)
    }

    fn connect(&self, _socket: CoreSocket) -> Result<Arc<dyn Connection>, CoreSocketsError> {
        Err(CoreSocketsError::NotOnThisSystem)
    }
}

#[cfg(unix)]
mod on_unix {
    use std::collections::{BTreeSet, HashMap};
    use std::fs::{self, DirBuilder, File, Metadata, OpenOptions, Permissions, TryLockError};
    use std::io::{self, ErrorKind, Read, Write};
    use std::net::Shutdown;
    use std::os::unix::fs::{
        DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt,
    };
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
    use std::time::{Duration, Instant};

    use super::UnixCoreSockets;
    use crate::platform::ports::core_sockets::{
        Connection, CoreSocket, CoreSocketsError, Listener,
    };

    /// The longest path a Unix socket can have, in bytes: the system keeps it in 104 bytes, the
    /// last of which ends the string.
    const LONGEST_SOCKET_PATH: usize = 103;

    /// How long a write waits for the other end to take it.
    const WRITE_WAIT: Duration = Duration::from_secs(30);

    /// How long to wait before trying again what failed for want of a free file handle.
    const TRY_AGAIN_AFTER: Duration = Duration::from_millis(10);

    /// How many probe files this process has made, so each has a name of its own.
    static PROBES: AtomicU64 = AtomicU64::new(0);

    /// Binds the socket `which` of `sockets`.
    ///
    /// The folder is made, or found, only the user's (see `open_the_folder`). The lock file of
    /// the repository is then locked, or its lock shared with the other socket of `sockets`, for
    /// as long as the listener lives: if another core holds it, that core is serving and the
    /// answer is `AlreadyServing`. Holding it, any socket file is left over from a core that
    /// ended, and is removed. Then the socket is bound. When the listener is dropped, the socket
    /// file is removed and then its share of the lock let go.
    pub(super) fn listen(
        sockets: &UnixCoreSockets,
        which: CoreSocket,
    ) -> Result<BoundSocket, CoreSocketsError> {
        let socket = Socket::of(sockets, which)?;
        socket.make_the_folder()?;
        let share = sockets.lock.share(&socket, socket.open_the_folder()?)?;
        socket.remove_a_left_over_socket()?;
        let listener = socket.bind()?;
        Ok(BoundSocket {
            socket,
            connections: Connections::waiting_on(listener),
            _share: share,
        })
    }

    /// Connects to the socket `which` of `sockets`.
    ///
    /// No folder, no socket, or a socket nobody answers is `NoCore`. A folder that is not only the
    /// user's is refused before anything is sent.
    pub(super) fn connect(
        sockets: &UnixCoreSockets,
        which: CoreSocket,
    ) -> Result<UnixConnection, CoreSocketsError> {
        let socket = Socket::of(sockets, which)?;
        socket.open_the_folder()?;
        socket.connect()
    }

    /// The paths of one socket and of its repository's lock file, the socket's known to fit the
    /// 103 bytes a socket path may have.
    struct Socket {
        which: CoreSocket,
        folder: PathBuf,
        /// The name the sockets, the lock file and the probes share, from the root's path.
        name: String,
        path: PathBuf,
        lock: PathBuf,
    }

    impl Socket {
        fn of(sockets: &UnixCoreSockets, which: CoreSocket) -> Result<Socket, CoreSocketsError> {
            let path = sockets.path_of(which);
            if path.as_os_str().len() > LONGEST_SOCKET_PATH {
                return Err(CoreSocketsError::Broken(too_long_text(&path)));
            }
            let name = sockets.name();
            Ok(Socket {
                which,
                folder: sockets.folder.clone(),
                lock: sockets.folder.join(format!("{name}.lock")),
                name,
                path,
            })
        }

        fn make_the_folder(&self) -> Result<(), CoreSocketsError> {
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
        fn open_the_folder(&self) -> Result<File, CoreSocketsError> {
            let folder = self.the_folder()?;
            let ours = self.our_user()?;
            if folder.uid() != ours {
                return Err(CoreSocketsError::Broken(not_ours_text(&self.folder)));
            }
            self.open_the_lock_file(ours)
        }

        /// What the folder is, read from an opened handle that is known to be the folder at the
        /// path and not a link: the two looks find the same file. Refused unless it is a folder
        /// with mode 0700.
        fn the_folder(&self) -> Result<Metadata, CoreSocketsError> {
            let by_path =
                fs::symlink_metadata(&self.folder).map_err(|error| match error.kind() {
                    ErrorKind::NotFound => CoreSocketsError::NoCore,
                    _ => broken_at(&self.folder, &error),
                })?;
            let by_handle = File::open(&self.folder)
                .and_then(|folder| folder.metadata())
                .map_err(|error| match error.kind() {
                    ErrorKind::PermissionDenied => {
                        CoreSocketsError::Broken(not_ours_text(&self.folder))
                    }
                    _ => broken_at(&self.folder, &error),
                })?;
            let one_file = by_path.dev() == by_handle.dev() && by_path.ino() == by_handle.ino();
            let mode = by_handle.permissions().mode() & 0o777;
            if !one_file || !by_handle.is_dir() || mode != 0o700 {
                return Err(CoreSocketsError::Broken(folder_mode_text(
                    &self.folder,
                    mode,
                )));
            }
            Ok(by_handle)
        }

        /// The user this process runs as: the owner of a probe file it makes in the folder, with
        /// `create_new`, which never opens a file that is there already and never follows a
        /// link, and then removes. A file of another name is tried when one is in the way, at
        /// most 100. A folder the user cannot write to is not theirs.
        fn our_user(&self) -> Result<u32, CoreSocketsError> {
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
                    Err(_) => return Err(CoreSocketsError::Broken(not_ours_text(&self.folder))),
                }
            }
            Err(CoreSocketsError::Broken(not_ours_text(&self.folder)))
        }

        /// A probe's path no other probe of this process has used: `<name>.probe-<process>-<n>`.
        fn next_probe(&self) -> PathBuf {
            let number = PROBES.fetch_add(1, Ordering::Relaxed);
            let name = format!("{}.probe-{}-{number}", self.name, std::process::id());
            self.folder.join(name)
        }

        /// The lock file, made if it is not there, refused unless it is a plain file, not a
        /// link, of the user `ours`.
        fn open_the_lock_file(&self, ours: u32) -> Result<File, CoreSocketsError> {
            let a_link = fs::symlink_metadata(&self.lock).is_ok_and(|found| !found.is_file());
            if a_link {
                return Err(CoreSocketsError::Broken(lock_file_text(&self.lock)));
            }
            let lock = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .open(&self.lock)
                .map_err(|_| CoreSocketsError::Broken(not_ours_text(&self.folder)))?;
            let found = lock
                .metadata()
                .map_err(|error| broken_at(&self.lock, &error))?;
            if !found.is_file() || found.uid() != ours {
                return Err(CoreSocketsError::Broken(lock_file_text(&self.lock)));
            }
            Ok(lock)
        }

        fn remove_a_left_over_socket(&self) -> Result<(), CoreSocketsError> {
            match fs::remove_file(&self.path) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(self.broken(&error)),
                _ => Ok(()),
            }
        }

        /// The listener on the socket, which is made only the user's (mode 0600). The folder is
        /// only theirs already; this keeps it so should the folder's mode ever be loosened.
        fn bind(&self) -> Result<UnixListener, CoreSocketsError> {
            let listener = UnixListener::bind(&self.path).map_err(|error| self.broken(&error))?;
            fs::set_permissions(&self.path, Permissions::from_mode(0o600))
                .map_err(|error| self.broken(&error))?;
            Ok(listener)
        }

        /// A connection to the core. No file, a file that is not a socket (left over, as
        /// `listen` would find it) or a socket nobody listens on is `NoCore`.
        fn connect(&self) -> Result<UnixConnection, CoreSocketsError> {
            if self.is_not_a_socket() {
                return Err(CoreSocketsError::NoCore);
            }
            let stream = UnixStream::connect(&self.path).map_err(|error| match error.kind() {
                ErrorKind::NotFound | ErrorKind::ConnectionRefused => CoreSocketsError::NoCore,
                _ => self.broken(&error),
            })?;
            stream
                .set_write_timeout(Some(WRITE_WAIT))
                .map_err(|error| match error.kind() {
                    // macOS refuses a timeout on a connection the core has already closed: it
                    // closed before anything was sent.
                    ErrorKind::InvalidInput => CoreSocketsError::NoCore,
                    _ => self.broken(&error),
                })?;
            Ok(self.connection(stream))
        }

        fn is_not_a_socket(&self) -> bool {
            // A connect to a plain file fails with an error the standard library does not name
            // (ENOTSOCK), so the file's type is looked at first.
            fs::symlink_metadata(&self.path).is_ok_and(|metadata| !metadata.file_type().is_socket())
        }

        /// The core's end of a connection it has taken, or `None` when its writes cannot be given
        /// their limit, so it is dropped unserved.
        fn taken(&self, stream: UnixStream) -> Option<UnixConnection> {
            match stream.set_write_timeout(Some(WRITE_WAIT)) {
                Ok(()) => Some(self.connection(stream)),
                // macOS refuses a timeout on a connection the client has already closed. What the
                // client wrote is still there to read, and a write fails at once, so it needs no
                // limit.
                Err(error) if error.kind() == ErrorKind::InvalidInput => {
                    Some(self.connection(stream))
                }
                Err(_) => None,
            }
        }

        fn connection(&self, stream: UnixStream) -> UnixConnection {
            UnixConnection {
                stream,
                path: self.path.clone(),
            }
        }

        fn broken(&self, error: &io::Error) -> CoreSocketsError {
            broken_at(&self.path, error)
        }
    }

    /// The repository's lock as the listeners of one `UnixCoreSockets` share it: held while any
    /// of them lives.
    #[derive(Debug, Default)]
    pub(super) struct SharedLock {
        held: Mutex<Weak<HeldLock>>,
    }

    /// The locked file, which lets the lock go when it closes, and the sockets bound under it.
    #[derive(Debug)]
    struct HeldLock {
        _file: File,
        bound: Mutex<BTreeSet<CoreSocket>>,
    }

    impl SharedLock {
        /// A share of the lock for `socket`: of the one held already, or of `file`, locked now.
        /// Another core holding it, or a share given for the same socket, is `AlreadyServing`:
        /// the socket's file is then live, not left over.
        fn share(&self, socket: &Socket, file: File) -> Result<Share, CoreSocketsError> {
            let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
            let lock = match held.upgrade() {
                Some(lock) => lock,
                None => Arc::new(take_the_lock(&socket.lock, file)?),
            };
            *held = Arc::downgrade(&lock);
            Share::of(lock, socket.which)
        }
    }

    fn take_the_lock(path: &Path, file: File) -> Result<HeldLock, CoreSocketsError> {
        match file.try_lock() {
            Ok(()) => Ok(HeldLock {
                _file: file,
                bound: Mutex::default(),
            }),
            Err(TryLockError::WouldBlock) => Err(CoreSocketsError::AlreadyServing),
            Err(TryLockError::Error(error)) => Err(broken_at(path, &error)),
        }
    }

    /// One socket's share of the lock, the only one for that socket. Dropping it lets the share
    /// go, and the lock with it when it was the last.
    struct Share {
        lock: Arc<HeldLock>,
        which: CoreSocket,
    }

    impl Share {
        fn of(lock: Arc<HeldLock>, which: CoreSocket) -> Result<Share, CoreSocketsError> {
            let first = lock
                .bound
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(which);
            if first {
                Ok(Share { lock, which })
            } else {
                Err(CoreSocketsError::AlreadyServing)
            }
        }
    }

    impl Drop for Share {
        fn drop(&mut self) {
            self.lock
                .bound
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&self.which);
        }
    }

    /// A bound socket, with the connections taken on it.
    pub(super) struct BoundSocket {
        socket: Socket,
        connections: Connections,
        /// Let go last, once `drop` has removed the socket's file.
        _share: Share,
    }

    impl Listener for BoundSocket {
        /// Takes connections, each served in its own thread, until `stop`, which connects once
        /// itself, so that the loop, waiting for the next connection, wakes and ends.
        ///
        /// The wake-up connect cannot wait for ever. It waits only when the listener has no room
        /// for another connection, and then the loop is not waiting: it takes the next one at
        /// once and ends. The listener is closed before the threads are joined, which ends such a
        /// connect.
        ///
        /// A `serve_one` that panics closes its own connection only. The others go on, and the
        /// panic reaches the caller once every one has finished.
        fn take_connections(
            &self,
            serve_one: &(dyn Fn(&dyn Connection) + Sync),
        ) -> Result<(), CoreSocketsError> {
            let Some(taking) = self.connections.start_taking() else {
                return Ok(());
            };
            std::thread::scope(|scope| {
                let ended = loop {
                    let stream = match self.next_connection(&taking.listener) {
                        Ok(Some(stream)) => stream,
                        Ok(None) => break Ok(()),
                        Err(error) => break Err(error),
                    };
                    match self.connections.take(&stream) {
                        Taken::Kept(kept) => {
                            scope.spawn(move || {
                                let _kept = kept;
                                if let Some(connection) = self.socket.taken(stream) {
                                    serve_one(&connection);
                                }
                            });
                        }
                        Taken::NotKept => {}
                        Taken::Stopping => break Ok(()),
                    }
                };
                self.connections.stop();
                drop(taking);
                ended
            })
        }

        fn stop(&self) {
            self.connections.stop();
            self.wake_the_loop();
        }
    }

    impl BoundSocket {
        /// The next connection, past any failure worth trying again, or `None` when the listener
        /// is found to be stopping before one is tried again.
        fn next_connection(
            &self,
            listener: &UnixListener,
        ) -> Result<Option<UnixStream>, CoreSocketsError> {
            loop {
                match listener.accept() {
                    Ok((connection, _)) => return Ok(Some(connection)),
                    Err(error) if worth_trying_again(&error) => {
                        if self.connections.stopping_after_a_pause() {
                            return Ok(None);
                        }
                    }
                    Err(error) => return Err(self.socket.broken(&error)),
                }
            }
        }

        /// Connects once to the loop that takes connections, if it runs, so that it sees that the
        /// listener is stopping.
        ///
        /// With no file handle free the connect fails while the loop may still be waiting, so it
        /// is tried again until one is free or the loop has ended. Any other failure is left: a
        /// refused connect means that the listener is closed, and so the loop over, or that it
        /// has no room, and then the loop is about to take a connection and end.
        fn wake_the_loop(&self) {
            while self.connections.are_being_taken() {
                match UnixStream::connect(&self.socket.path) {
                    Err(error) if no_handle_is_free(&error) => {
                        self.connections.pause_while_taking();
                    }
                    _ => return,
                }
            }
        }
    }

    impl Drop for BoundSocket {
        fn drop(&mut self) {
            // Gone already is as good as removed: there is nothing to report either way.
            let _ = fs::remove_file(&self.socket.path);
        }
    }

    /// Whether a failed `accept` is worth trying again rather than ending the listening: a client
    /// that gave up while being taken, a signal, or no file handle free for now.
    fn worth_trying_again(error: &io::Error) -> bool {
        matches!(
            error.kind(),
            ErrorKind::ConnectionAborted | ErrorKind::Interrupted
        ) || no_handle_is_free(error)
    }

    /// Whether a call failed because the system, or this process, has no file handle free: ENFILE
    /// (23) and EMFILE (24), the same numbers on Linux and macOS, which the standard library does
    /// not name.
    fn no_handle_is_free(error: &io::Error) -> bool {
        matches!(error.raw_os_error(), Some(23 | 24))
    }

    /// The connections being served, each kept by a second handle so that `stop` can end it, and
    /// whether the listener is stopping. One lock covers both, so a connection taken as it stops
    /// is either ended by `stop` or not served at all.
    struct Connections {
        open: Mutex<Open>,
        /// Told when the listener is stopping, and when the loop that takes connections ends.
        changed: Condvar,
    }

    struct Open {
        /// The bound listener, until `start_taking` gives it to the loop or `stop` closes it.
        waiting: Option<UnixListener>,
        /// Whether the loop that takes connections is running.
        being_taken: bool,
        stopping: bool,
        next: u64,
        handles: HashMap<u64, UnixStream>,
    }

    /// What became of a connection `Connections::take` was given.
    enum Taken<'a> {
        /// To be served, and kept for as long.
        Kept(Kept<'a>),
        /// No second handle could be made (no file handle free), so it is dropped unserved.
        NotKept,
        /// The listener is stopping, so it is dropped unserved.
        Stopping,
    }

    /// One connection's place among those `stop` ends. Dropping it closes the second handle, also
    /// when the serving panicked: the client would otherwise wait on it until `stop`.
    struct Kept<'a> {
        connections: &'a Connections,
        number: u64,
    }

    impl Drop for Kept<'_> {
        fn drop(&mut self) {
            self.connections.locked().handles.remove(&self.number);
        }
    }

    /// The listener while the loop takes connections from it. Dropping it says that the loop has
    /// ended, and closes the listener.
    struct Taking<'a> {
        connections: &'a Connections,
        listener: UnixListener,
    }

    impl Drop for Taking<'_> {
        fn drop(&mut self) {
            self.connections.locked().being_taken = false;
            self.connections.changed.notify_all();
        }
    }

    impl Connections {
        fn waiting_on(listener: UnixListener) -> Connections {
            Connections {
                open: Mutex::new(Open {
                    waiting: Some(listener),
                    being_taken: false,
                    stopping: false,
                    next: 0,
                    handles: HashMap::new(),
                }),
                changed: Condvar::new(),
            }
        }

        fn locked(&self) -> MutexGuard<'_, Open> {
            self.open.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// The listener to take connections from, given once. `None` after `stop`.
        fn start_taking(&self) -> Option<Taking<'_>> {
            let mut open = self.locked();
            let listener = open.waiting.take()?;
            open.being_taken = true;
            Some(Taking {
                connections: self,
                listener,
            })
        }

        fn take(&self, connection: &UnixStream) -> Taken<'_> {
            let mut open = self.locked();
            if open.stopping {
                return Taken::Stopping;
            }
            let Ok(handle) = connection.try_clone() else {
                return Taken::NotKept;
            };
            let number = open.next;
            open.next += 1;
            open.handles.insert(number, handle);
            Taken::Kept(Kept {
                connections: self,
                number,
            })
        }

        /// Marks the listener as stopping and ends the reading side of every open connection: a
        /// thread waiting to read gets the end at once and finishes. A thread already answering
        /// still writes its reply. A listener no loop has taken yet is closed, so a connect to it
        /// is refused rather than left waiting.
        ///
        /// The second handles are closed too, since they have done their work: `stop` needs a
        /// free handle to wake the loop, and there may be no other.
        fn stop(&self) {
            let mut open = self.locked();
            open.stopping = true;
            open.waiting = None;
            for (_, handle) in open.handles.drain() {
                // Already closed by the client is as good as ended.
                let _ = handle.shutdown(Shutdown::Read);
            }
            self.changed.notify_all();
        }

        fn are_being_taken(&self) -> bool {
            self.locked().being_taken
        }

        /// Whether the listener is stopping, once it is or a short pause is over.
        fn stopping_after_a_pause(&self) -> bool {
            self.pause_while(|open| !open.stopping).stopping
        }

        /// A short pause, cut short when the loop that takes connections ends.
        fn pause_while_taking(&self) {
            drop(self.pause_while(|open| open.being_taken));
        }

        /// Waits while `unchanged` holds, at most `TRY_AGAIN_AFTER`.
        fn pause_while(&self, unchanged: impl Fn(&Open) -> bool) -> MutexGuard<'_, Open> {
            self.changed
                .wait_timeout_while(self.locked(), TRY_AGAIN_AFTER, |open| unchanged(open))
                .unwrap_or_else(PoisonError::into_inner)
                .0
        }
    }

    /// One end of a connection, and the path of its socket, which its errors name.
    pub(super) struct UnixConnection {
        stream: UnixStream,
        path: PathBuf,
    }

    impl Connection for UnixConnection {
        fn read(&self, buffer: &mut [u8], until: Option<Instant>) -> io::Result<usize> {
            self.wait_to_read(until)
                .and_then(|()| (&self.stream).read(buffer))
                .map_err(|error| self.named(&error))
        }

        fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
            (&self.stream)
                .write_all(bytes)
                .map_err(|error| self.named(&error))
        }

        fn end_writing(&self) {
            // Already closed by the other end is as good as ended.
            let _ = self.stream.shutdown(Shutdown::Write);
        }
    }

    impl UnixConnection {
        /// Makes the next read wait until the moment `until` at most, or for ever with `None`.
        fn wait_to_read(&self, until: Option<Instant>) -> io::Result<()> {
            let left = until.map(|until| until.saturating_duration_since(Instant::now()));
            if left.is_some_and(|left| left.is_zero()) {
                return Err(ErrorKind::TimedOut.into());
            }
            match self.stream.set_read_timeout(left) {
                // macOS refuses a timeout on a connection the other end has closed. The read
                // then gives what is left, or the end, without waiting.
                Err(error) if error.kind() == ErrorKind::InvalidInput => Ok(()),
                set => set,
            }
        }

        /// The error with the socket's path in its text, and of the same kind, but for a wait
        /// that ran out: the system calls that `WouldBlock`, and here it is `TimedOut`.
        fn named(&self, error: &io::Error) -> io::Error {
            let kind = match error.kind() {
                ErrorKind::WouldBlock => ErrorKind::TimedOut,
                kind => kind,
            };
            io::Error::new(kind, at_path_text(&self.path, error))
        }
    }

    fn broken_at(path: &Path, error: &io::Error) -> CoreSocketsError {
        CoreSocketsError::Broken(at_path_text(path, error))
    }

    fn at_path_text(path: &Path, error: &io::Error) -> String {
        format!("{}: {error}", path.display())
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
}
