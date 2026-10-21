//! The open-time release check (09 §7.4) as a native shell runs it: the
//! shared decisions of `desen_shell::update`, the two requests carried by
//! the platform's HTTP client, and the release kept in the data folder for
//! the next open. The app runs the archive it has meanwhile; nothing here
//! changes what is running. Offline, a refused answer or a bad archive
//! keep what the folder had.

#![forbid(unsafe_code)]

use desen_core::base::sha256::{Digest, sha256};
use desen_frame::{Header, HttpBody, HttpMethod, HttpRequest, Response, ResponsePart};
use desen_shell::update::{Build, Lookup, Release, Request, check_archive, lookup_answer};

use crate::Problem;
use crate::storage::{DataDir, write_atomically};

/// The request ids of the update's own HTTP client.
pub const LOOKUP: u64 = 1;
pub const ARCHIVE: u64 = 2;

/// The most a registry answer may hold: an archive is at most 16 MiB.
const ANSWER_LIMIT: usize = 16 * 1024 * 1024;

/// How long the registry has to answer the head of a request, in ms.
const TIMEOUT_MS: u32 = 15_000;

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Idle,
    Looking,
    Fetching(Release),
    Done,
}

/// One answer as it arrives.
#[derive(Debug, Default)]
struct Answer {
    status: Option<u16>,
    body: Vec<u8>,
    too_large: bool,
}

pub struct Updater {
    build: Build,
    data: DataDir,
    /// The hash of the archive running now: a release with it is current.
    running: Option<Digest>,
    state: State,
    answer: Answer,
    problems: Vec<Problem>,
    /// What the check found, for the developer.
    note: Option<String>,
}

/// One of the update's requests as the platform's HTTP client takes it.
fn http(id: u64, request: Request) -> HttpRequest {
    HttpRequest {
        id,
        method: if request.post { HttpMethod::Post } else { HttpMethod::Get },
        url: request.url,
        headers: if request.post {
            vec![Header { name: "Content-Type".into(), value: "application/json".into() }]
        } else {
            Vec::new()
        },
        body: request.post.then_some(HttpBody::Bytes(request.body)),
        credentials: Vec::new(),
        cookies: false,
        stream: None,
        timeout: TIMEOUT_MS,
    }
}

impl Updater {
    pub fn new(build: Build, data: DataDir, running: Option<Digest>) -> Updater {
        Updater {
            build,
            data,
            running,
            state: State::Idle,
            answer: Answer::default(),
            problems: Vec::new(),
            note: None,
        }
    }

    /// The lookup, once.
    pub fn start(&mut self) -> Option<HttpRequest> {
        if self.state != State::Idle {
            return None;
        }
        self.state = State::Looking;
        Some(http(LOOKUP, self.build.lookup()))
    }

    /// Whether the check is over.
    pub fn done(&self) -> bool {
        self.state == State::Done
    }

    /// Whether a request is out: the lookup or the archive.
    pub fn waiting(&self) -> bool {
        matches!(self.state, State::Looking | State::Fetching(_))
    }

    /// What the check found, once it is over.
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    pub fn take_problems(&mut self) -> Vec<Problem> {
        std::mem::take(&mut self.problems)
    }

    /// A part of the answer to the request in progress; returns the next
    /// request, when the answer calls for one.
    pub fn response(&mut self, response: Response) -> Option<HttpRequest> {
        let expected = match self.state {
            State::Looking => LOOKUP,
            State::Fetching(_) => ARCHIVE,
            State::Idle | State::Done => return None,
        };
        if response.request != expected {
            return None;
        }
        match response.part {
            ResponsePart::Head { status, .. } => self.answer.status = Some(status),
            ResponsePart::Chunk { bytes } => {
                if self.answer.body.len() + bytes.len() > ANSWER_LIMIT {
                    self.answer.too_large = true;
                } else {
                    self.answer.body.extend(bytes);
                }
            }
            ResponsePart::Progress { .. } => {}
            ResponsePart::Error { reason } => {
                self.finish(
                    None,
                    Some(format!("the registry did not answer ({reason:?}); the app keeps what it has")),
                );
            }
            ResponsePart::End => return self.answered(),
        }
        None
    }

    fn answered(&mut self) -> Option<HttpRequest> {
        let answer = std::mem::take(&mut self.answer);
        let Some(status) = answer.status else {
            self.finish(None, Some("the registry's answer had no status".into()));
            return None;
        };
        if answer.too_large {
            self.finish(None, Some("the registry's answer exceeds 16 MiB".into()));
            return None;
        }
        match std::mem::replace(&mut self.state, State::Done) {
            State::Looking => match lookup_answer(&self.build, status, &answer.body) {
                Ok(Lookup::Nothing) => {
                    self.finish(Some("no release for this build".into()), None);
                    None
                }
                Ok(Lookup::Released(release)) => {
                    if self.has(&release) {
                        self.finish(Some(format!("release {} is current", release.version)), None);
                        return None;
                    }
                    let request = http(ARCHIVE, self.build.archive(&release));
                    self.state = State::Fetching(release);
                    Some(request)
                }
                Err(problem) => {
                    self.finish(None, Some(format!("the release lookup failed: {problem}")));
                    None
                }
            },
            State::Fetching(release) => {
                match check_archive(&self.build, &release, status, &answer.body) {
                    Ok(()) => match self.keep(&release, &answer.body) {
                        Ok(()) => self.finish(
                            Some(format!("release {} runs from the next open", release.version)),
                            None,
                        ),
                        Err(problem) => self.finish(None, Some(problem.0)),
                    },
                    Err(problem) => {
                        self.finish(None, Some(format!("release {} is refused: {problem}", release.version)))
                    }
                }
                None
            }
            State::Idle | State::Done => None,
        }
    }

    /// Whether the release is running now, or already kept whole for the
    /// next open: its record and an archive with its hash.
    fn has(&self, release: &Release) -> bool {
        let Some(digest) = release.digest() else { return false };
        if Some(digest) == self.running {
            return true;
        }
        let kept =
            std::fs::read(self.data.current_release()).ok().and_then(|bytes| Release::from_json(&bytes));
        kept.is_some_and(|kept| kept == *release)
            && std::fs::read(self.data.archive(&release.hash)).is_ok_and(|archive| sha256(&archive) == digest)
    }

    /// Keeps the checked archive as the current one: the archive goes
    /// under its hash first, then the record replaces the old one in one
    /// rename. Until then the old record names the old archive, which
    /// stays.
    fn keep(&self, release: &Release, archive: &[u8]) -> Result<(), Problem> {
        write_atomically(&self.data.archive(&release.hash), archive)?;
        write_atomically(&self.data.current_release(), release.to_json().as_bytes())?;
        crate::load::prune(&self.data);
        Ok(())
    }

    fn finish(&mut self, note: Option<String>, problem: Option<String>) {
        self.state = State::Done;
        self.note = note;
        self.problems.extend(problem.map(Problem));
    }
}

#[cfg(test)]
mod tests {
    use desen_core::base::archive::{Archive, Entry};
    use desen_core::base::sha256::to_hex;
    use desen_frame::NetworkFailure;

    use super::*;
    use crate::storage::tests::TempDir;

    const BINDINGS: &[u8] = br#"{"desen":1,"package":"acme/notes","api":"https://api.example","actions":{}}"#;

    fn build() -> Build {
        Build::new("https://registry.example/", BINDINGS.to_vec(), desen_shell::update::Platform::Ios)
            .unwrap()
    }

    fn archive(version: &str) -> Vec<u8> {
        let manifest = format!(
            "desen 1\n\npackage acme/notes\n  version: \"{version}\"\n  engine: \"1.0\"\n  entry: home\n"
        );
        Archive::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: manifest.into_bytes() },
            Entry {
                path: "pages/home.dsn".into(),
                bytes: b"page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n".to_vec(),
            },
        ])
        .unwrap()
        .to_bytes()
    }

    fn metadata(version: &str, bytes: &[u8]) -> Vec<u8> {
        format!(
            r#"{{"identity":"acme/notes","version":"{version}","engine":"1.0","hash":"{}"}}"#,
            to_hex(&sha256(bytes))
        )
        .into_bytes()
    }

    /// Gives `body` with `status` as the answer to `request`.
    fn answer(updater: &mut Updater, request: u64, status: u16, body: &[u8]) -> Option<HttpRequest> {
        assert_eq!(
            updater.response(Response { request, part: ResponsePart::Head { status, headers: Vec::new() } }),
            None
        );
        assert_eq!(
            updater.response(Response { request, part: ResponsePart::Chunk { bytes: body.to_vec() } }),
            None
        );
        updater.response(Response { request, part: ResponsePart::End })
    }

    fn folder(name: &str) -> (TempDir, DataDir) {
        let temp = TempDir::new(name);
        let data = DataDir::new(temp.0.join("data"));
        std::fs::create_dir_all(data.root()).unwrap();
        (temp, data)
    }

    #[test]
    fn a_new_release_is_fetched_checked_and_kept_for_the_next_open() {
        let (_temp, data) = folder("update-new");
        let bytes = archive("1.2.0");
        let mut updater = Updater::new(build(), data.clone(), None);
        let lookup = updater.start().unwrap();
        assert_eq!(
            (lookup.id, lookup.method, lookup.url.as_str()),
            (LOOKUP, HttpMethod::Post, "https://registry.example/v1/releases")
        );
        assert!(updater.waiting() && updater.start().is_none(), "once");
        let fetch = answer(&mut updater, LOOKUP, 200, &metadata("1.2.0", &bytes)).unwrap();
        assert_eq!(fetch.id, ARCHIVE);
        assert_eq!(fetch.url, "https://registry.example/v1/packages/acme/notes/archive?version=1.2.0");
        assert_eq!(answer(&mut updater, ARCHIVE, 200, &bytes), None);
        assert!(updater.done() && updater.take_problems().is_empty());
        assert_eq!(updater.note(), Some("release 1.2.0 runs from the next open"));
        let kept = Release::from_json(&std::fs::read(data.current_release()).unwrap()).unwrap();
        assert_eq!(std::fs::read(data.archive(&kept.hash)).unwrap(), bytes);
        assert!(kept.is_for(&build()) && kept.version == "1.2.0");

        // The next open has it: nothing is fetched again.
        let mut again = Updater::new(build(), data.clone(), None);
        again.start().unwrap();
        assert_eq!(answer(&mut again, LOOKUP, 200, &metadata("1.2.0", &bytes)), None);
        assert_eq!(again.note(), Some("release 1.2.0 is current"));
        // Nor when it is the archive running now.
        let (_other, empty) = folder("update-running");
        let mut running = Updater::new(build(), empty.clone(), Some(sha256(&bytes)));
        running.start().unwrap();
        assert_eq!(answer(&mut running, LOOKUP, 200, &metadata("1.2.0", &bytes)), None);
        assert!(!empty.current_release().exists());
    }

    #[test]
    fn offline_a_refused_answer_or_a_bad_archive_keep_what_the_folder_had() {
        let (_temp, data) = folder("update-keep");
        let old = archive("1.1.0");
        let mut first = Updater::new(build(), data.clone(), None);
        first.start().unwrap();
        answer(&mut first, LOOKUP, 200, &metadata("1.1.0", &old)).unwrap();
        answer(&mut first, ARCHIVE, 200, &old);
        let record = std::fs::read(data.current_release()).unwrap();

        let mut offline = Updater::new(build(), data.clone(), None);
        offline.start().unwrap();
        let failed =
            Response { request: LOOKUP, part: ResponsePart::Error { reason: NetworkFailure::Network } };
        assert_eq!(offline.response(failed), None);
        assert!(offline.done());
        assert!(offline.take_problems()[0].0.contains("keeps what it has"));

        let new = archive("1.2.0");
        let mut tampered = new.clone();
        let at = tampered.len() - 2;
        tampered[at] ^= 1;
        let mut bad = Updater::new(build(), data.clone(), None);
        bad.start().unwrap();
        answer(&mut bad, LOOKUP, 200, &metadata("1.2.0", &new)).unwrap();
        assert_eq!(answer(&mut bad, ARCHIVE, 200, &tampered), None);
        assert!(bad.take_problems()[0].0.starts_with("release 1.2.0 is refused"));
        let mut missing = Updater::new(build(), data.clone(), None);
        missing.start().unwrap();
        answer(&mut missing, LOOKUP, 200, &metadata("1.2.0", &new)).unwrap();
        assert_eq!(answer(&mut missing, ARCHIVE, 404, b"{}"), None);
        let mut nothing = Updater::new(build(), data.clone(), None);
        nothing.start().unwrap();
        assert_eq!(answer(&mut nothing, LOOKUP, 404, b"{}"), None);
        assert_eq!(nothing.note(), Some("no release for this build"));

        assert_eq!(std::fs::read(data.current_release()).unwrap(), record, "the working release stays");
        let kept = Release::from_json(&record).unwrap();
        assert_eq!(std::fs::read(data.archive(&kept.hash)).unwrap(), old);
        assert!(
            !data.archive(&to_hex(&sha256(&tampered))).exists()
                && !data.archive(&to_hex(&sha256(&new))).exists()
        );
    }

    #[test]
    fn a_keep_cut_short_leaves_the_working_release_and_is_fetched_again() {
        let (_temp, data) = folder("update-half");
        let (old, new) = (archive("1.1.0"), archive("1.2.0"));
        let mut first = Updater::new(build(), data.clone(), None);
        first.start().unwrap();
        answer(&mut first, LOOKUP, 200, &metadata("1.1.0", &old)).unwrap();
        answer(&mut first, ARCHIVE, 200, &old);
        let record = std::fs::read(data.current_release()).unwrap();
        // A crash after 1.2.0's archive was written and before its record:
        // the record still names 1.1.0, whose archive is there.
        write_atomically(&data.archive(&to_hex(&sha256(&new))), &new).unwrap();
        assert_eq!(std::fs::read(data.current_release()).unwrap(), record);
        assert_eq!(std::fs::read(data.archive(&Release::from_json(&record).unwrap().hash)).unwrap(), old);
        // The next check does not take a file for a kept release: 1.2.0 is
        // fetched again and kept whole.
        let mut again = Updater::new(build(), data.clone(), None);
        again.start().unwrap();
        let fetch = answer(&mut again, LOOKUP, 200, &metadata("1.2.0", &new));
        assert_eq!(fetch.map(|f| f.id), Some(ARCHIVE));
        assert_eq!(answer(&mut again, ARCHIVE, 200, &new), None);
        let kept = Release::from_json(&std::fs::read(data.current_release()).unwrap()).unwrap();
        assert_eq!((kept.version.as_str(), std::fs::read(data.archive(&kept.hash)).unwrap()), ("1.2.0", new));
        assert!(!data.archive(&to_hex(&sha256(&old))).exists(), "the archive no record names goes");
    }
}
