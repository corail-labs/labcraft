//! A newer version (ide.md 2, "A newer version"; decisions of the owner, 2026-12-11, #331): the desktop app asks GitHub
//! for the latest release of LabCraft, at start and once a day while `updates.check` is on, and at once for
//! `Help > Check for updates`, on a thread of its own, and gives the window what it found. The request is that of
//! `craft-update` (no network code here): one GET, with nothing about the user, the machine or the project, and a
//! User-Agent without the version. `LABCRAFT_NO_UPDATE_CHECK` (cli.md 8) stops every request.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, SystemTime};

use craft_update::http::Fetched;
use kit_i18n::{Said, says};
use labcraft_ide::updates::{Found, Release};

/// The repository of the releases, `owner/name`, from the one address the window gives.
pub fn repo() -> &'static str {
    labcraft_ide::catalog::REPOSITORY.trim_start_matches("https://github.com/")
}

/// The one request a check makes.
pub fn latest() -> String {
    format!("https://api.github.com/repos/{}/releases/latest", repo())
}
/// The User-Agent that GitHub requires, without the version: the comparison is made here.
pub const USER_AGENT: &str = "LabCraft";
/// The variable that stops every request, for a machine without network or under a policy.
pub const OFF_VARIABLE: &str = "LABCRAFT_NO_UPDATE_CHECK";

/// After an answer, the next check at start or each day.
pub const DAY: Duration = Duration::from_secs(24 * 3600);
/// After a failure, the next try.
pub const RETRY: Duration = Duration::from_secs(3600);
/// The least wait after GitHub's limit, whatever it says.
const LEAST_WAIT: Duration = Duration::from_secs(60);

/// Why GitHub gave no release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Offline, a timeout, an answer that does not read: why.
    Failed(Said),
    /// GitHub's limit of requests is reached, until it ends in this long, when it said.
    Limited(Option<Duration>),
}

/// Asks GitHub for the body of its latest release (blocking: it runs on the thread of the check). Tests give their own.
pub type Source = Arc<dyn Fn() -> Result<String, Failure> + Send + Sync>;

/// The answer of a check on its way: whether `Help > Check for updates` waits for it.
struct Waiting {
    receiver: Receiver<Result<String, Failure>>,
    asked: bool,
}

/// The checks of the app.
pub struct Checker {
    source: Source,
    /// The version of this app.
    running: String,
    /// `LABCRAFT_NO_UPDATE_CHECK`: no request at all.
    off: bool,
    /// When the next check at start or each day is due, on the clock of the wall, which goes on while the computer
    /// sleeps; none, at once.
    next: Option<SystemTime>,
    waiting: Option<Waiting>,
    /// This copy installs a newer release itself (`Install now`): the copy that the MSI installed (ide.md 2).
    installs: bool,
    /// The newer release found last, as `craft-update` reads it: what `Install now` downloads.
    newest: Option<craft_update::Release>,
}

impl Checker {
    /// The checks of this app: GitHub, unless the variable says no.
    pub fn of_the_process() -> Checker {
        let checker = Checker::new(Arc::new(ask_github), labcraft_ide::VERSION, stops_every_request(std::env::var_os(OFF_VARIABLE)));
        checker.installing(crate::install::installed_by_the_msi())
    }

    pub fn new(source: Source, running: &str, off: bool) -> Checker {
        Checker { source, running: running.to_owned(), off, next: None, waiting: None, installs: false, newest: None }
    }

    /// Whether this copy installs a newer release itself (`Install now`).
    pub fn installing(mut self, installs: bool) -> Checker {
        self.installs = installs;
        self
    }

    /// The newer release found last, of this version, for `Install now`.
    pub fn newest(&self, version: &str) -> Option<&craft_update::Release> {
        self.newest.as_ref().filter(|release| release.version.as_ref().is_some_and(|found| found.to_string() == version))
    }

    /// Each frame: what a check came to, if one answered, and whether it was asked by hand; else starts the check at
    /// start or of the day when one is due and `by_itself` (`updates.check`) allows it. `wake` is called when an
    /// answer comes, so that the window draws it.
    pub fn tick(&mut self, now: SystemTime, by_itself: bool, wake: impl Fn() + Send + 'static) -> Option<(Found, bool)> {
        if let Some(waiting) = &self.waiting {
            let answer = match waiting.receiver.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err(Failure::Failed(says!("the check stopped (a bug of LabCraft)"))),
            };
            let asked = waiting.asked;
            self.waiting = None;
            let (found, wait) = self.judge(answer);
            self.next = Some(now + wait);
            return Some((found, asked));
        }
        if by_itself && self.due_in(now) == Some(Duration::ZERO) {
            return self.start(now, false, wake);
        }
        None
    }

    /// How long until the check at start or of the day is due, while none is on its way: the window draws a frame then,
    /// though nothing else wakes it.
    pub fn due_in(&self, now: SystemTime) -> Option<Duration> {
        if self.off || self.waiting.is_some() {
            return None;
        }
        let wait = self.next.and_then(|next| next.duration_since(now).ok()).unwrap_or(Duration::ZERO);
        // A clock set back, past a wait longer than a day: due now, rather than in days.
        Some(if wait > DAY { Duration::ZERO } else { wait })
    }

    /// `Help > Check for updates`: a check at once, even with `updates.check` off, whose answer [`Self::tick`] gives as
    /// asked; a check already on its way becomes asked. Under the variable, the answer at once that this computer does
    /// not check.
    pub fn ask(&mut self, now: SystemTime, wake: impl Fn() + Send + 'static) -> Option<(Found, bool)> {
        if self.off {
            return Some((Found::Off, true));
        }
        match &mut self.waiting {
            Some(waiting) => {
                waiting.asked = true;
                None
            }
            None => self.start(now, true, wake),
        }
    }

    fn start(&mut self, now: SystemTime, asked: bool, wake: impl Fn() + Send + 'static) -> Option<(Found, bool)> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let source = Arc::clone(&self.source);
        let spawned = std::thread::Builder::new().name("labcraft-updates".to_owned()).spawn(move || {
            let _ = sender.send(source());
            wake();
        });
        match spawned {
            Ok(_) => {
                self.waiting = Some(Waiting { receiver, asked });
                None
            }
            Err(error) => {
                self.next = Some(now + RETRY);
                Some((Found::Failed(says!("the check cannot start ({error})", error = error.to_string())), asked))
            }
        }
    }

    /// What an answer of GitHub says, and how long until the next check at start or each day.
    fn judge(&mut self, answer: Result<String, Failure>) -> (Found, Duration) {
        match answer {
            Ok(body) => match newer(&body, &self.running, self.installs) {
                Ok((found, newest)) => {
                    self.newest = newest;
                    (found, DAY)
                }
                Err(why) => (Found::Failed(why), RETRY),
            },
            Err(Failure::Failed(why)) => (Found::Failed(why), RETRY),
            Err(Failure::Limited(ends)) => {
                let said = match ends {
                    Some(ends) => {
                        says!("GitHub's limit of requests is reached; try again in {minutes} min", minutes = ends.as_secs().div_ceil(60).max(1))
                    }
                    None => says!("GitHub's limit of requests is reached; try again later"),
                };
                (Found::Failed(said), ends.map_or(RETRY, |ends| ends.clamp(LEAST_WAIT, DAY)))
            }
        }
    }

    /// Waits for the answer of the check on its way (tests).
    #[cfg(test)]
    fn settle(&mut self) {
        if let Some(waiting) = &self.waiting
            && let Ok(answer) = waiting.receiver.recv_timeout(Duration::from_secs(10))
        {
            let (sender, receiver) = std::sync::mpsc::channel();
            let _ = sender.send(answer);
            self.waiting = Some(Waiting { receiver, asked: waiting.asked });
        }
    }
}

/// Whether the value of `LABCRAFT_NO_UPDATE_CHECK` stops every request: any value but empty.
pub fn stops_every_request(value: Option<std::ffi::OsString>) -> bool {
    value.is_some_and(|value| !value.is_empty())
}

/// The release that the body of GitHub's latest release gives, when it is newer than `running` as semver says: a
/// published release, never a draft or a pre-release. Not `craft_update::version::offers_update`, which offers a build
/// from source (`0.7.0-dev`) only a greater `X.Y.Z`: here semver decides, and `0.7.0` is newer than `0.7.0-dev`.
/// With it, as `craft-update` reads it, for `Install now`, which this copy offers when it `installs` and the release has
/// the MSI.
pub fn newer(body: &str, running: &str, installs: bool) -> Result<(Found, Option<craft_update::Release>), Said> {
    let release = craft_update::parse_github_release(body, repo()).map_err(Said::message)?;
    let running = craft_update::parse_version(running).ok_or_else(|| says!("this LabCraft has no version that reads ({running})", running))?;
    let Some(version) = &release.version else { return Err(says!("the latest release has no version ({tag})", tag = &release.tag)) };
    if release.prerelease || !version.pre.is_empty() || !craft_update::is_newer(version, &running) {
        return Ok((Found::UpToDate, None));
    }
    let installs = installs && release.assets.iter().any(|asset| asset.name == crate::install::MSI);
    let found = Release { version: version.to_string(), notes: release.notes.clone(), page: release.html_url.clone(), installs };
    Ok((Found::Newer(found), Some(release)))
}

/// The request to GitHub, by `craft-update`.
fn ask_github() -> Result<String, Failure> {
    let failed = |why| Failure::Failed(Said::message(why));
    let http = craft_update::Http::new(USER_AGENT).map_err(failed)?;
    match http.get_api(&latest(), None).map_err(failed)? {
        Fetched::Body { text, .. } => Ok(text),
        Fetched::RateLimited { reset } => {
            let ends = reset.map(|reset| Duration::from_secs(u64::try_from(reset.saturating_sub(craft_update::now())).unwrap_or(0)));
            Err(Failure::Limited(ends))
        }
        Fetched::NotFound => Err(Failure::Failed(says!("GitHub has no release of LabCraft"))),
        Fetched::NotModified => Err(Failure::Failed(says!("GitHub answered 304 to a request that kept nothing"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A release of GitHub's API, as `releases/latest` gives it.
    fn body(tag: &str) -> String {
        serde_json::json!({
            "tag_name": tag,
            "name": tag,
            "draft": false,
            "prerelease": false,
            "body": "What changed.",
            "html_url": format!("https://github.com/corail-labs/labcraft/releases/tag/{tag}"),
            "assets": [],
        })
        .to_string()
    }

    /// A source that answers what the test says, and counts the requests.
    fn giving(answer: Result<String, Failure>) -> (Source, Arc<Mutex<usize>>) {
        let count = Arc::new(Mutex::new(0));
        let counted = Arc::clone(&count);
        let source: Source = Arc::new(move || {
            if let Ok(mut count) = counted.lock() {
                *count += 1;
            }
            answer.clone()
        });
        (source, count)
    }

    /// A time of the wall clock, the same at each run.
    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_765_000_000)
    }

    fn requests(count: &Arc<Mutex<usize>>) -> usize {
        count.lock().map_or(0, |count| *count)
    }

    /// The answer of the first check at start, with `updates.check` on.
    fn at_start(answer: Result<String, Failure>, running: &str) -> Option<(Found, bool)> {
        let (source, _) = giving(answer);
        let mut checker = Checker::new(source, running, false);
        let now = now();
        assert_eq!(checker.tick(now, true, || {}), None, "the answer comes on a later frame");
        checker.settle();
        checker.tick(now, true, || {})
    }

    #[test]
    fn a_newer_release_is_found_and_the_same_or_an_older_is_not() {
        let newer = Release {
            version: "0.8.0".to_owned(),
            notes: "What changed.".to_owned(),
            page: "https://github.com/corail-labs/labcraft/releases/tag/v0.8.0".to_owned(),
            installs: false,
        };
        assert_eq!(at_start(Ok(body("v0.8.0")), "0.7.0"), Some((Found::Newer(newer), false)));
        assert_eq!(at_start(Ok(body("v0.7.0")), "0.7.0"), Some((Found::UpToDate, false)));
        assert_eq!(at_start(Ok(body("v0.6.0")), "0.7.0"), Some((Found::UpToDate, false)));
        // A build `-dev` newer than the last release sees nothing; one before it sees the release.
        assert_eq!(at_start(Ok(body("v0.7.0")), "0.8.0-dev"), Some((Found::UpToDate, false)));
        assert!(matches!(at_start(Ok(body("v0.7.0")), "0.7.0-dev"), Some((Found::Newer(_), false))));
    }

    #[test]
    fn install_now_only_in_the_copy_of_the_msi_and_for_a_release_with_the_msi() {
        let with_msi = |name: &str| {
            let mut release: serde_json::Value = serde_json::from_str(&body("v0.8.0")).unwrap();
            release["assets"] = serde_json::json!([{
                "name": name,
                "size": 4,
                "browser_download_url": format!("https://github.com/corail-labs/labcraft/releases/download/v0.8.0/{name}"),
            }]);
            release.to_string()
        };
        let installs = |body: &str, msi_copy: bool| match newer(body, "0.7.0", msi_copy) {
            Ok((Found::Newer(release), Some(_))) => release.installs,
            other => panic!("{other:?}"),
        };
        assert!(installs(&with_msi(crate::install::MSI), true));
        assert!(!installs(&with_msi(crate::install::MSI), false), "a copy from the zip, or Linux and macOS");
        assert!(!installs(&with_msi("labcraft-0.8.0-windows-x64.zip"), true), "a release without the MSI");
        let (source, _) = giving(Ok(with_msi(crate::install::MSI)));
        let mut checker = Checker::new(source, "0.7.0", false).installing(true);
        checker.tick(now(), true, || {});
        checker.settle();
        checker.tick(now(), true, || {});
        assert_eq!(checker.newest("0.8.0").map(|release| release.tag.as_str()), Some("v0.8.0"), "kept for Install now");
        assert!(checker.newest("0.9.0").is_none());
    }

    #[test]
    fn a_pre_release_is_never_offered() {
        let mut flagged: serde_json::Value = serde_json::from_str(&body("v0.8.0")).unwrap();
        flagged["prerelease"] = serde_json::json!(true);
        assert_eq!(at_start(Ok(flagged.to_string()), "0.7.0"), Some((Found::UpToDate, false)));
        assert_eq!(at_start(Ok(body("v0.8.0-rc.1")), "0.7.0"), Some((Found::UpToDate, false)));
    }

    #[test]
    fn an_error_or_no_network_is_a_failure_tried_again_an_hour_later() {
        let why = Said::as_it_is("couldn't reach GitHub (dns failed)".to_owned());
        let offline = Failure::Failed(why.clone());
        assert_eq!(at_start(Err(offline), "0.7.0"), Some((Found::Failed(why), false)));
        assert!(matches!(at_start(Ok("<html>".to_owned()), "0.7.0"), Some((Found::Failed(_), false))), "an answer that does not read");
        let (source, count) = giving(Err(Failure::Failed(Said::as_it_is("offline".to_owned()))));
        let mut checker = Checker::new(source, "0.7.0", false);
        let start = now();
        checker.tick(start, true, || {});
        checker.settle();
        assert!(checker.tick(start, true, || {}).is_some());
        assert_eq!(checker.tick(start + RETRY - Duration::from_secs(1), true, || {}), None);
        assert_eq!(requests(&count), 1, "not before the hour");
        checker.tick(start + RETRY, true, || {});
        checker.settle();
        assert_eq!(requests(&count), 2, "again after the hour");
    }

    #[test]
    fn the_limit_of_github_is_waited_for() {
        let (source, count) = giving(Err(Failure::Limited(Some(Duration::from_secs(600)))));
        let mut checker = Checker::new(source, "0.7.0", false);
        let start = now();
        checker.tick(start, true, || {});
        checker.settle();
        let said = checker.tick(start, true, || {});
        let why = says!("GitHub's limit of requests is reached; try again in {minutes} min", minutes = 10_u64);
        assert_eq!(said, Some((Found::Failed(why), false)));
        checker.tick(start + Duration::from_secs(599), true, || {});
        assert_eq!(requests(&count), 1);
        checker.tick(start + Duration::from_secs(600), true, || {});
        checker.settle();
        assert_eq!(requests(&count), 2);
    }

    #[test]
    fn a_check_each_day_after_an_answer() {
        let (source, count) = giving(Ok(body("v0.7.0")));
        let mut checker = Checker::new(source, "0.7.0", false);
        let start = now();
        checker.tick(start, true, || {});
        checker.settle();
        checker.tick(start, true, || {});
        checker.tick(start + DAY - Duration::from_secs(1), true, || {});
        assert_eq!(requests(&count), 1);
        checker.tick(start + DAY, true, || {});
        checker.settle();
        assert_eq!(requests(&count), 2);
    }

    #[test]
    fn the_key_off_stops_the_checks_by_itself_and_help_still_asks() {
        let (source, count) = giving(Ok(body("v0.8.0")));
        let mut checker = Checker::new(source, "0.7.0", false);
        let now = now();
        assert_eq!(checker.tick(now, false, || {}), None);
        assert_eq!(requests(&count), 0, "no check at start with updates.check off");
        assert_eq!(checker.ask(now, || {}), None);
        checker.settle();
        assert!(matches!(checker.tick(now, false, || {}), Some((Found::Newer(_), true))), "Help > Check for updates answers");
        assert_eq!(requests(&count), 1);
    }

    #[test]
    fn the_variable_stops_every_request() {
        let (source, count) = giving(Ok(body("v0.8.0")));
        let mut checker = Checker::new(source, "0.7.0", true);
        let now = now();
        assert_eq!(checker.tick(now, true, || {}), None);
        assert_eq!(checker.ask(now, || {}), Some((Found::Off, true)), "Help says this computer does not check");
        assert_eq!(checker.tick(now + DAY, true, || {}), None);
        assert_eq!(requests(&count), 0);
    }

    #[test]
    fn any_value_of_the_variable_but_empty_stops_every_request() {
        assert!(stops_every_request(Some("1".into())));
        assert!(stops_every_request(Some("no".into())), "any value");
        assert!(!stops_every_request(Some("".into())));
        assert!(!stops_every_request(None));
    }

    #[test]
    fn the_next_check_of_the_day_is_due_when_a_frame_is_drawn_for_it() {
        let (source, _) = giving(Ok(body("v0.7.0")));
        let mut checker = Checker::new(source, "0.7.0", false);
        let start = now();
        assert_eq!(checker.due_in(start), Some(Duration::ZERO), "at start");
        checker.tick(start, true, || {});
        assert_eq!(checker.due_in(start), None, "on its way");
        checker.settle();
        checker.tick(start, true, || {});
        assert_eq!(checker.due_in(start + Duration::from_secs(3600)), Some(DAY - Duration::from_secs(3600)));
        assert_eq!(Checker::new(giving(Ok(String::new())).0, "0.7.0", true).due_in(start), None, "under the variable, never");
    }

    #[test]
    fn a_clock_set_back_makes_the_check_due() {
        let (source, _) = giving(Ok(body("v0.7.0")));
        let mut checker = Checker::new(source, "0.7.0", false);
        let start = now();
        checker.tick(start, true, || {});
        checker.settle();
        checker.tick(start, true, || {});
        assert_eq!(checker.due_in(start + Duration::from_secs(3600)), Some(DAY - Duration::from_secs(3600)), "an hour later");
        assert_eq!(checker.due_in(start - Duration::from_secs(3600)), Some(Duration::ZERO), "set back: due now, not in more than a day");
    }

    #[test]
    fn the_request_goes_to_the_repository_of_the_window() {
        assert_eq!(repo(), "corail-labs/labcraft");
        assert_eq!(latest(), "https://api.github.com/repos/corail-labs/labcraft/releases/latest");
    }

    #[test]
    fn a_check_on_its_way_becomes_asked() {
        let (source, count) = giving(Ok(body("v0.7.0")));
        let mut checker = Checker::new(source, "0.7.0", false);
        let now = now();
        checker.tick(now, true, || {});
        assert_eq!(checker.ask(now, || {}), None);
        checker.settle();
        assert_eq!(checker.tick(now, true, || {}), Some((Found::UpToDate, true)));
        assert_eq!(requests(&count), 1, "one request for both");
    }
}
