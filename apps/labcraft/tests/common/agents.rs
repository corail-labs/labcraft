//! What the tests of the agents of the window share: a folder of their own, and a window of the app on a project, its
//! session on its thread and its channel open, with a user who answers its questions as the test says.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use labcraft::agents::{Agents, Channel};
use labcraft::session::{Handle, Opening};
use labcraft_cli::attach;
use labcraft_ide::Host;
use labcraft_ide::agents::{Answer, Asks};
use serde_json::Value;

pub const PROGRAM: &str = include_str!("../../../../examples/check_voltage.lcf");
pub const VERDICT: &str = include_str!("../../../../examples/Verdict.lct");

/// A folder of its own for a test, outside the repository, with the folder of the channel; removed with it.
pub struct Scratch(pub PathBuf);

impl Scratch {
    /// `labcraft-{kind}-{name}-{process}`, empty but for `channel`.
    pub fn new(kind: &str, name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-{kind}-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("channel")).unwrap();
        Scratch(path.canonicalize().unwrap())
    }

    /// The project `name`, made with the program and the type of `examples/`.
    pub fn add_project(&self, name: &str) {
        std::fs::create_dir_all(self.0.join(name)).unwrap();
        std::fs::write(self.0.join(name).join("check_voltage.lcf"), PROGRAM).unwrap();
        std::fs::write(self.0.join(name).join("Verdict.lct"), VERDICT).unwrap();
    }

    /// The canonical folder `name`.
    pub fn folder(&self, name: &str) -> PathBuf {
        self.0.join(name).canonicalize().unwrap()
    }

    pub fn channel(&self) -> PathBuf {
        self.0.join("channel")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the user answers to a question, given the name it is signed with, as it comes; none: not yet.
pub type User = Box<dyn Fn(&Asks, &str) -> Option<Answer> + Send>;

/// A window of the app: the session of its project, its agents and their channel, and its user.
pub struct Window {
    pub channel: Option<Channel>,
    pub handle: Option<Handle>,
    pub agents: Arc<Agents>,
    answering: Arc<AtomicBool>,
    user: Option<std::thread::JoinHandle<Vec<Asks>>>,
}

impl Window {
    /// Opens the project at `root`, its channel in `channel`, its questions waiting `wait`, an editing command of an
    /// agent waiting at most `gesture_wait` for the end of a gesture.
    pub fn open_at(channel: &Path, root: &Path, wait: Duration, gesture_wait: Duration, answer: User) -> Window {
        let opening = Opening {
            folder: root.to_path_buf(),
            lib_paths: Vec::new(),
            user_settings: serde_json::Map::new(),
            style: None,
            new: false,
            function: None,
            gesture_wait,
        };
        let (handle, reply) = Handle::spawn(opening, Box::new(|| {})).unwrap();
        reply.wait(Duration::from_secs(60)).expect("the project opens").unwrap();
        let agents = Arc::new(Agents::waiting(root, wait, Box::new(|| {})));
        let opened = Channel::open_in(channel, root, handle.sender(), handle.served().unwrap(), agents.clone()).unwrap();
        assert!(std::ptr::eq(opened.agents(), &*agents));
        let answering = Arc::new(AtomicBool::new(true));
        let (asked, going) = (agents.clone(), answering.clone());
        let user = std::thread::spawn(move || {
            let (mut seen, mut ids) = (Vec::new(), Vec::new());
            while going.load(Ordering::SeqCst) {
                for question in asked.questions(true).unwrap_or_default() {
                    if !ids.contains(&question.id) {
                        ids.push(question.id);
                        seen.push(question.asks.clone());
                    }
                    if let Some(answer) = answer(&question.asks, &question.signed) {
                        asked.answer(question.id, answer);
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            seen
        });
        Window { channel: Some(opened), handle: Some(handle), agents, answering, user: Some(user) }
    }

    pub fn handle(&self) -> &Handle {
        self.handle.as_ref().unwrap()
    }

    /// The file of its channel, as `labcraft-cli mcp` finds it.
    pub fn entry(&self) -> attach::Entry {
        attach::read_entry(&self.channel.as_ref().unwrap().file()).unwrap()
    }

    /// A command of the user, from the window.
    pub fn user(&self, id: &str, params: Value) -> Value {
        self.handle().send(id, params).wait(Duration::from_secs(60)).unwrap().unwrap()
    }

    /// Closes the window: what the user was asked, each question once.
    pub fn close(mut self) -> Vec<Asks> {
        self.answering.store(false, Ordering::SeqCst);
        let asked = joined(self.user.take().unwrap(), "the user of the window");
        // Dropped, the channel joins the thread that accepts, and the handle the thread of the session.
        let channel = self.channel.take();
        joined(std::thread::spawn(move || drop(channel)), "the channel of the window, as it closes");
        let handle = self.handle.take();
        joined(std::thread::spawn(move || drop(handle)), "the session of the window, as it closes");
        asked
    }
}

/// How long a test waits for a thread to end before it fails (#418).
pub const END_WAIT: Duration = Duration::from_secs(60);

/// What `thread` returned, once it ended within [`END_WAIT`]; the test fails naming `what` otherwise, the thread left
/// behind.
#[expect(clippy::disallowed_methods, reason = "a test of the desktop app, never built for WASM")]
pub fn joined<T>(thread: std::thread::JoinHandle<T>, what: &str) -> T {
    let deadline = Instant::now() + END_WAIT;
    while !thread.is_finished() {
        assert!(Instant::now() < deadline, "{what} did not end within {} s", END_WAIT.as_secs());
        std::thread::sleep(Duration::from_millis(10));
    }
    thread.join().unwrap()
}
