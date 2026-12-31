//! The door the agent's hook knocks on: it says what the person said while the agent was busy.
//!
//! The words are kept until the hook says it has printed them.

use std::fs::{DirBuilder, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

use crate::app::session::{About, Handle, Held};
use crate::domain::hook::{Answer, FromHook, Greeting, MOST_LINE, folder};
use crate::domain::ports::{Later, Running};
use crate::domain::talk::{News, Told};

/// How long the hook is given to say the next thing. It only takes 150 ms in all.
const PATIENCE: Duration = Duration::from_secs(1);

#[derive(Debug, thiserror::Error)]
#[error("the hook's socket cannot be made: {0}")]
pub(crate) struct NoSocket(#[from] io::Error);

struct Door {
    task: tokio::task::JoinHandle<()>,
    socket: PathBuf,
}

impl Running for Door {
    fn close(self: Box<Self>) -> Later<'static> {
        Box::pin(async move {
            let Self { task, socket } = *self;
            task.abort();
            task.await.ok();
            if let Err(error) = std::fs::remove_file(&socket) {
                tracing::warn!(%error, "the hook's socket was not removed");
            }
            // Gone too when no other call is using it.
            if let Some(folder) = socket.parent() {
                std::fs::remove_dir(folder).ok();
            }
        })
    }
}

/// Makes the folder, or checks that the one there is ours alone.
fn private(folder: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(folder) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let found = std::fs::symlink_metadata(folder)?;
    if !found.is_dir() {
        return Err(io::Error::other("it is not a folder"));
    }
    // Setting the mode fails unless the folder is ours.
    std::fs::set_permissions(folder, Permissions::from_mode(0o700))
}

/// Takes away sockets left by apps that were killed.
fn sweep(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        let refused = std::os::unix::net::UnixStream::connect(&path)
            .is_err_and(|error| error.kind() == io::ErrorKind::ConnectionRefused);
        if refused && let Err(error) = std::fs::remove_file(&path) {
            tracing::debug!(%error, "an old socket stayed");
        }
    }
}

/// Listens for the hooks of the agent that started us. Returns the door and its socket's path.
///
/// # Errors
///
/// When the socket cannot be made.
pub(crate) fn listen(
    session: Handle,
    greeting: Greeting,
) -> Result<(Box<dyn Running>, PathBuf), NoSocket> {
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let folder = folder();
    private(&folder)?;
    sweep(&folder);
    let n = CALLS.fetch_add(1, Ordering::Relaxed);
    let socket = folder.join(format!("{}-{n}.sock", std::process::id()));
    let listener = UnixListener::bind(&socket)?;
    let task = tokio::spawn(accept(listener, session, greeting));
    let door = Door {
        task,
        socket: socket.clone(),
    };
    Ok((Box::new(door), socket))
}

async fn accept(listener: UnixListener, session: Handle, greeting: Greeting) {
    let mut hooks = 0_u64;
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                hooks = hooks.saturating_add(1);
                // One at a time: a hook is over within 150 ms, and a stuck one within two waits.
                serve(stream, &session, &greeting, hooks).await;
            }
            Err(error) => {
                tracing::warn!(%error, "a hook could not be let in");
                tokio::time::sleep(PATIENCE).await;
            }
        }
    }
}

async fn line(reader: &mut BufReader<UnixStream>) -> Option<FromHook> {
    let mut line = String::new();
    let mut limited = reader.take(MOST_LINE);
    let read = limited.read_line(&mut line);
    tokio::time::timeout(PATIENCE, read).await.ok()?.ok()?;
    serde_json::from_str(&line).ok()
}

async fn write(
    reader: &mut BufReader<UnixStream>,
    value: &(impl serde::Serialize + Sync),
) -> Option<()> {
    let mut json = serde_json::to_vec(value).ok()?;
    json.push(b'\n');
    let write = reader.get_mut().write_all(&json);
    tokio::time::timeout(PATIENCE, write).await.ok()?.ok()
}

async fn serve(stream: UnixStream, session: &Handle, greeting: &Greeting, hook: u64) {
    let mut reader = BufReader::new(stream);
    if write(&mut reader, greeting).await.is_none() {
        return;
    }
    // A hook of another session reads the greeting and leaves.
    let about = match line(&mut reader).await {
        Some(FromHook::Ask) => About::Nothing,
        Some(FromHook::Using(kind)) => About::Tool(kind),
        Some(FromHook::Forgot) => return session.forgot().await,
        _ => return,
    };
    let (told, news, say_first) = match session.hook_asks(hook, about).await {
        Some(Held::Words(told, news)) => (*told, news, false),
        Some(Held::SayFirst) => (Told::default(), News::default(), true),
        None => (Told::default(), News::default(), false),
    };
    // A hook can only carry text, so a picture becomes a note about where to find it.
    let note = news.note.or_else(|| {
        (!news.pictures.is_empty())
            .then(|| "Call look with picture true to see what they drew.".to_owned())
    });
    let answer = Answer {
        said: told.said,
        unsure: told.unsure,
        each: told.each,
        heard_of_you: told.heard_of_you,
        not_said: told.not_said,
        on_board: news.on_board,
        note,
        board: news.board,
        not_drawn: news.not_drawn,
        still_drawing: news.still_drawing,
        say_first,
    };
    let shown = write(&mut reader, &answer).await;
    if answer.said.is_none() {
        return;
    }
    if shown.is_some() && line(&mut reader).await == Some(FromHook::Ack) {
        session.hook_acks(hook).await;
    } else {
        session.hook_dies(hook).await;
    }
}
