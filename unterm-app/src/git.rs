//! What git says about the directory a pane is in.
//!
//! Read-only, deliberately. A terminal that stages and commits for you is a
//! git client with a shell attached, and the shell is right there -- what is
//! missing when you are looking at a terminal is not the ability to run `git
//! add`, it is knowing whether you are on the branch you think you are and
//! what is dirty before you run something.
//!
//! Parsing is separated from running so it can be checked without a
//! repository. Porcelain v1 is the format to parse: it is the one git
//! promises not to change, and every line is fixed-width where it matters.

/// What a repository looks like right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub branch: String,
    /// Commits this branch is ahead of its upstream, and behind it.
    pub ahead: usize,
    pub behind: usize,
    pub entries: Vec<Entry>,
}

/// One changed path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The two-letter code git prints: index state, then worktree state.
    pub code: String,
    pub path: String,
}

impl Status {
    /// A one-line summary, for a heading.
    pub fn summary(&self) -> String {
        let mut parts = vec![if self.branch.is_empty() {
            "(detached)".to_string()
        } else {
            self.branch.clone()
        }];
        if self.ahead > 0 {
            parts.push(format!("↑{}", self.ahead));
        }
        if self.behind > 0 {
            parts.push(format!("↓{}", self.behind));
        }
        parts.push(match self.entries.len() {
            0 => "clean".to_string(),
            1 => "1 change".to_string(),
            count => format!("{count} changes"),
        });
        parts.join("  ")
    }
}

/// Parse `git status --porcelain=v1 --branch`.
///
/// Unrecognised lines are skipped rather than guessed at: a status panel that
/// invents an entry is worse than one that shows fewer.
pub fn parse(output: &str) -> Status {
    let mut status = Status::default();
    for line in output.lines() {
        if let Some(header) = line.strip_prefix("## ") {
            parse_branch(header, &mut status);
        } else if line.len() > 3 {
            // Two code characters, a space, then the path. Renames read
            // `R  old -> new`; the new name is the one that exists now.
            let (code, rest) = line.split_at(2);
            let path = rest.trim_start();
            let path = path.rsplit(" -> ").next().unwrap_or(path);
            status.entries.push(Entry {
                code: code.trim().to_string(),
                path: path.trim_matches('"').to_string(),
            });
        }
    }
    status
}

/// The `## branch...upstream [ahead 1, behind 2]` header.
fn parse_branch(header: &str, status: &mut Status) {
    let (names, tracking) = match header.split_once(" [") {
        Some((names, tracking)) => (names, tracking.trim_end_matches(']')),
        None => (header, ""),
    };
    // `main...origin/main` -- the local name is the part before the dots.
    status.branch = names
        .split("...")
        .next()
        .unwrap_or(names)
        .trim()
        .to_string();
    if status.branch == "HEAD (no branch)" {
        status.branch.clear();
    }

    for part in tracking.split(", ") {
        if let Some(count) = part.strip_prefix("ahead ") {
            status.ahead = count.trim().parse().unwrap_or(0);
        } else if let Some(count) = part.strip_prefix("behind ") {
            status.behind = count.trim().parse().unwrap_or(0);
        }
    }
}

/// A command that does not flash a console window.
///
/// This is a GUI binary with no console of its own, so starting a console
/// program makes Windows pop one for it and take it away again. Opening the
/// git panel did exactly that, and it is very visible. No-op elsewhere.
pub fn hidden_command(program: &str) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command
        .stdin(std::process::Stdio::null())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_OPTIONAL_LOCKS", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// What the panel has to show.
///
/// Three answers, not two. "No git installed" and "not a repository" look the
/// same from a failed command and mean completely different things: one is
/// "this folder is not tracked", the other is "this terminal cannot tell you".
/// Reporting the first when the second is true sends someone looking for a
/// `.git` directory that is right there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Panel {
    Status(Status),
    NotARepository,
    NoGit,
}

impl Panel {
    /// The heading this answer deserves.
    pub fn heading(&self) -> String {
        let title = unterm_services::i18n::t("menu.git_panel");
        match self {
            Panel::Status(status) => format!("{title}  {}", status.summary()),
            Panel::NotARepository => {
                format!(
                    "{title}  ({})",
                    unterm_services::i18n::t("git.not_a_repository")
                )
            }
            Panel::NoGit => format!("{title}  ({})", unterm_services::i18n::t("git.no_git")),
        }
    }

    pub fn entries(&self) -> &[Entry] {
        match self {
            Panel::Status(status) => &status.entries,
            _ => &[],
        }
    }
}

/// Ask git about `directory`.
pub fn read(directory: &std::path::Path) -> Panel {
    let output = hidden_command("git")
        .args(["status", "--porcelain=v1", "--branch"])
        .current_dir(directory)
        .output();
    match output {
        // Git ran and said no: this is not a repository.
        Ok(output) if !output.status.success() => Panel::NotARepository,
        Ok(output) => Panel::Status(parse(&String::from_utf8_lossy(&output.stdout))),
        // Git did not run at all.
        Err(_) => Panel::NoGit,
    }
}

/// How long a reading stays good. Two seconds: long enough that a bar
/// refreshing four times a second does not run git four times a second, short
/// enough that a commit shows up while you are still looking at the window.
const CACHE_TTL: std::time::Duration = std::time::Duration::from_millis(2000);

/// The longest a reading may be kept while nothing seems to happen.
///
/// Every `git status` is three programs on Windows (git, its child and a
/// console host). One every two seconds, all day, is a quarter of a million
/// program starts -- and a graphics driver that loses a little kernel memory
/// at each start turned that into gigabytes.
const CACHE_TTL_QUIET: std::time::Duration = std::time::Duration::from_secs(30);

/// Backoff cap while the Git side panel is open: still responsive on edits,
/// without spawning 130,000+ Windows processes a day when left open idle.
const CACHE_TTL_PANEL_QUIET: std::time::Duration = std::time::Duration::from_secs(10);

const PRUNE_MIN_SIZE: usize = 256;
const PRUNE_AFTER: std::time::Duration = std::time::Duration::from_secs(600);

type Cache = std::collections::HashMap<std::path::PathBuf, (std::time::Instant, Panel)>;

/// How long the bar leaves one directory alone, and what its repository
/// looked like when that was decided.
type Pace = (std::time::Duration, Mark);

/// When `HEAD`, the index, and `logs/HEAD` were last written: a commit, amend,
/// reset, checkout or `git add` moves one of them, and looking costs no program start.
type Mark = [Option<std::time::SystemTime>; 3];

fn pace() -> &'static parking_lot::Mutex<std::collections::HashMap<std::path::PathBuf, Pace>> {
    static PACE: std::sync::OnceLock<
        parking_lot::Mutex<std::collections::HashMap<std::path::PathBuf, Pace>>,
    > = std::sync::OnceLock::new();
    PACE.get_or_init(Default::default)
}

fn mark(directory: &std::path::Path) -> Mark {
    let Some(dot) = directory
        .ancestors()
        .map(|parent| parent.join(".git"))
        .find(|dot| dot.exists())
    else {
        return [None, None, None];
    };
    // In a worktree `.git` is a file that says where the real one is.
    let folder = match std::fs::read_to_string(&dot) {
        Ok(text) => match (text.trim().strip_prefix("gitdir:"), dot.parent()) {
            (Some(path), Some(parent)) => parent.join(path.trim()),
            _ => dot,
        },
        Err(_) => dot,
    };
    ["HEAD", "index", "logs/HEAD"].map(|name| {
        std::fs::metadata(folder.join(name))
            .and_then(|found| found.modified())
            .ok()
    })
}

/// The wait after a reading: short after a change, doubling while there is none.
fn next_wait(last: std::time::Duration, changed: bool) -> std::time::Duration {
    next_wait_capped(last, changed, CACHE_TTL_QUIET)
}

fn next_wait_capped(
    last: std::time::Duration,
    changed: bool,
    cap: std::time::Duration,
) -> std::time::Duration {
    if changed {
        CACHE_TTL
    } else {
        (last * 2).clamp(CACHE_TTL, cap)
    }
}

fn cache() -> &'static parking_lot::Mutex<Cache> {
    static CACHE: std::sync::OnceLock<parking_lot::Mutex<Cache>> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn prune_caches_if_large() {
    let mut cache_guard = cache().lock();
    if cache_guard.len() <= PRUNE_MIN_SIZE {
        return;
    }
    cache_guard.retain(|_, (at, _)| at.elapsed() < PRUNE_AFTER);
    let mut pace_guard = pace().lock();
    pace_guard.retain(|dir, _| cache_guard.contains_key(dir));
}

/// What git says about `directory`, reading again only when the last answer
/// has gone stale. A directory where nothing changes is asked less and less
/// often, up to [`CACHE_TTL_QUIET`]; a commit, checkout or `git add` is seen at
/// the next look all the same.
///
/// **Blocks.** Running git costs tens of milliseconds and a frame is sixteen,
/// so this belongs on the thread that refreshes the bar, never on the one that
/// draws it.
pub fn read_cached(directory: &std::path::Path) -> Panel {
    read_cached_capped(directory, CACHE_TTL_QUIET)
}

fn read_cached_capped(directory: &std::path::Path, cap: std::time::Duration) -> Panel {
    let known = cache().lock().get(directory).cloned();
    let paced = pace().lock().get(directory).copied();
    let wait = paced.map_or(CACHE_TTL, |(wait, _)| wait.min(cap));
    let mut moved = false;
    if let Some((at, panel)) = &known {
        let age = at.elapsed();
        if age < CACHE_TTL {
            return panel.clone();
        }
        moved = paced.is_some_and(|(_, seen)| seen != mark(directory));
        if age < wait && !moved {
            return panel.clone();
        }
    }
    // Taken before git runs, so a commit made meanwhile is not missed.
    let seen = mark(directory);
    let panel = read(directory);
    let changed = moved || known.map_or(true, |(_, before)| before != panel);
    pace()
        .lock()
        .insert(directory.to_path_buf(), (next_wait_capped(wait, changed, cap), seen));
    cache().lock().insert(
        directory.to_path_buf(),
        (std::time::Instant::now(), panel.clone()),
    );
    prune_caches_if_large();
    panel
}

struct GitPollJob {
    directory: std::path::PathBuf,
    prev_panel: Option<Panel>,
    cap: std::time::Duration,
}

fn poll_refreshing() -> &'static parking_lot::Mutex<std::collections::HashSet<std::path::PathBuf>> {
    static REFRESHING: std::sync::OnceLock<
        parking_lot::Mutex<std::collections::HashSet<std::path::PathBuf>>,
    > = std::sync::OnceLock::new();
    REFRESHING.get_or_init(Default::default)
}

/// Persistent worker thread shared by `branch_hint` and `read_nonblocking`
/// so steady-state sidebar/panel polling does not churn OS threads.
fn git_poll_worker() -> Option<&'static std::sync::mpsc::SyncSender<GitPollJob>> {
    static TX: std::sync::OnceLock<Option<std::sync::mpsc::SyncSender<GitPollJob>>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<GitPollJob>(64);
        std::thread::Builder::new()
            .name("git-poll".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let fresh = read_cached_capped(&job.directory, job.cap);
                    poll_refreshing().lock().remove(&job.directory);
                    // Only request a repaint if the branch/status actually changed,
                    // avoiding a self-perpetuating repaint -> spawn loop while idle.
                    if job.prev_panel.as_ref() != Some(&fresh) {
                        crate::mcp_host::request_repaint();
                    }
                }
            })
            .ok()
            .map(|_| tx)
    })
    .as_ref()
}

fn enqueue_git_poll(
    directory: &std::path::Path,
    prev_panel: Option<Panel>,
    cap: std::time::Duration,
) {
    let dir = directory.to_path_buf();
    if poll_refreshing().lock().insert(dir.clone()) {
        let queued = git_poll_worker().is_some_and(|tx| {
            tx.try_send(GitPollJob {
                directory: dir.clone(),
                prev_panel,
                cap,
            })
            .is_ok()
        });
        if !queued {
            poll_refreshing().lock().remove(&dir);
        }
    }
}

/// The branch `directory` is on, from whatever is already known -- never
/// waiting for git.
///
/// For the sidebar, which draws every tab's branch on every frame and cannot
/// afford a git run per row. An unknown or stale answer schedules one refresh
/// in the background (one at a time per directory), so a row fills in a
/// moment after its tab first appears and follows a checkout within seconds.
pub fn branch_hint(directory: &std::path::Path) -> Option<String> {
    let known = cache().lock().get(directory).map(|(at, panel)| (at.elapsed(), panel.clone()));
    let stale = known.as_ref().map_or(true, |(age, _)| *age >= CACHE_TTL * 15);
    if stale {
        enqueue_git_poll(directory, known.as_ref().map(|(_, p)| p.clone()), CACHE_TTL_QUIET);
    }
    match known?.1 {
        // Whole: the strip fits it to the pixels it has, cutting the middle
        // once. Pre-cut to 28 characters here, it was cut a second time there.
        Panel::Status(status) if !status.branch.is_empty() => Some(status.branch.clone()),
        _ => None,
    }
}

/// Number of dirty entries already cached for `directory` without spawning any git process.
pub fn cached_dirty_count(directory: &std::path::Path) -> usize {
    match cache().lock().get(directory).map(|(_, panel)| panel) {
        Some(Panel::Status(status)) => status.entries.len(),
        _ => 0,
    }
}

/// Non-blocking read of the git panel for `directory`, suitable for the GUI
/// render/input thread. Returns the cached panel immediately (or a clean empty
/// placeholder while the first background probe is in flight) and schedules a
/// background refresh when missing or stale (backing off up to
/// [`CACHE_TTL_PANEL_QUIET`] while idle and waking immediately on repo changes).
pub fn read_nonblocking(directory: &std::path::Path) -> Panel {
    let known = cache()
        .lock()
        .get(directory)
        .map(|(at, panel)| (at.elapsed(), panel.clone()));
    let wait = pace()
        .lock()
        .get(directory)
        .map_or(CACHE_TTL, |(w, _)| (*w).min(CACHE_TTL_PANEL_QUIET));
    let stale = known.as_ref().map_or(true, |(age, _)| {
        *age >= wait
            || (*age >= CACHE_TTL
                && pace()
                    .lock()
                    .get(directory)
                    .is_some_and(|(_, seen)| *seen != mark(directory)))
    });
    if stale {
        enqueue_git_poll(
            directory,
            known.as_ref().map(|(_, p)| p.clone()),
            CACHE_TTL_PANEL_QUIET,
        );
    }
    known
        .map(|(_, panel)| panel)
        .unwrap_or_else(|| Panel::Status(Status::default()))
}

/// The longest branch name the bar will print in full.
///
/// Long enough for the ones people type and the ones tools generate up to a
/// point; past it, a name is a sentence and it pushes everything else off the
/// bar.
const BRANCH_LIMIT: usize = 28;

/// A branch name short enough for a bar, cut in the middle.
///
/// The middle, because both ends carry meaning and neither one alone
/// identifies the branch: `agent/fix-windows-input-instance-stability` cut
/// from the end is `agent/fix-windows-input-inst`, which is every branch that
/// session opened. Keeping both ends says which one this is.
///
/// This is the one place a value here is abbreviated rather than dropped. A
/// branch always has a name, so there is no "nothing to show" to fall back to,
/// and a bar that goes blank because the branch name got long is worse than
/// one that shortens it.
fn shorten_branch(branch: &str) -> String {
    let characters: Vec<char> = branch.chars().collect();
    if characters.len() <= BRANCH_LIMIT {
        return branch.to_string();
    }
    // One for the ellipsis, and the head gets the odd character: the prefix is
    // where the convention lives (`agent/`, `feature/`, an issue number).
    let room = BRANCH_LIMIT - 1;
    let tail = room / 2;
    let head = room - tail;
    format!(
        "{}\u{2026}{}",
        characters[..head].iter().collect::<String>(),
        characters[characters.len() - tail..]
            .iter()
            .collect::<String>()
    )
}

/// `<branch> *3 +1 -2` -- what the top bar shows.
///
/// Only for a repository: a directory that is not one has nothing to say here,
/// and "not a repository" belongs in the panel that was opened to ask, not in
/// a bar nobody was reading.
pub fn render_segment(panel: &Panel) -> String {
    let Panel::Status(status) = panel else {
        return String::new();
    };
    if status.branch.is_empty() && status.entries.is_empty() {
        return String::new();
    }
    let branch = if status.branch.is_empty() {
        "(detached)".to_string()
    } else {
        shorten_branch(&status.branch)
    };
    let mut out = format!("{} {branch}", unterm_render::box_glyphs::BRANCH);
    if !status.entries.is_empty() {
        out.push_str(&format!(" *{}", status.entries.len()));
    }
    if status.ahead > 0 {
        out.push_str(&format!(" +{}", status.ahead));
    }
    if status.behind > 0 {
        out.push_str(&format!(" -{}", status.behind));
    }
    out
}

/// Read the unified diff for a single file (`path`) inside `directory`,
/// returning `(diff_lines, first_changed_line_number)`.
/// Works for both tracked modified files and untracked (`??`) files.
pub fn file_diff(directory: &std::path::Path, path: &str, code: &str) -> (Vec<String>, Option<usize>) {
    let mut raw = String::new();
    if code == "??" {
        let full = directory.join(path);
        if let Ok(content) = std::fs::read_to_string(&full) {
            raw.push_str(&format!("--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n", content.lines().count()));
            for line in content.lines().take(120) {
                raw.push('+');
                raw.push_str(line);
                raw.push('\n');
            }
        }
    } else {
        if let Ok(out) = hidden_command("git")
            .args(["--no-pager", "diff", "--no-ext-diff", "--no-textconv", "HEAD", "--", path])
            .current_dir(directory)
            .output()
        {
            raw = String::from_utf8_lossy(&out.stdout).to_string();
        }
        if raw.trim().is_empty() {
            if let Ok(out) = hidden_command("git")
                .args(["--no-pager", "diff", "--no-ext-diff", "--no-textconv", "--", path])
                .current_dir(directory)
                .output()
            {
                raw = String::from_utf8_lossy(&out.stdout).to_string();
            }
        }
    }
    let first_line = parse_first_hunk_line(&raw);
    let lines: Vec<String> = raw
        .lines()
        .filter(|l| {
            !l.starts_with("diff --git")
                && !l.starts_with("index ")
                && !l.starts_with("--- ")
                && !l.starts_with("+++ ")
        })
        .take(140)
        .map(str::to_string)
        .collect();
    (lines, first_line)
}

/// Extract the starting new-file line number from the first `@@ -a,b +c,d @@` hunk header.
pub fn parse_first_hunk_line(diff_text: &str) -> Option<usize> {
    for line in diff_text.lines() {
        if let Some(rest) = line.strip_prefix("@@ ") {
            let plus_part = rest.split_whitespace().find(|w| w.starts_with('+'))?;
            let line_str = plus_part
                .trim_start_matches('+')
                .split(',')
                .next()
                .unwrap_or("");
            if let Ok(n) = line_str.parse::<usize>() {
                return Some(n.max(1));
            }
        }
    }
    None
}

/// Revert a single file in `directory` back to `HEAD` (or remove it if untracked `??`).
pub fn revert_file(directory: &std::path::Path, path: &str, code: &str) -> Result<(), String> {
    if code == "??" {
        let target = directory.join(path);
        if target.is_dir() {
            std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
        } else if target.exists() {
            std::fs::remove_file(&target).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let out = hidden_command("git")
        .args(["checkout", "HEAD", "--", path])
        .current_dir(directory)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    // Clear cache so the Git panel updates immediately.
    cache().lock().remove(directory);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_directory_is_asked_less_often_and_a_change_resets_it() {
        let mut wait = CACHE_TTL;
        let mut reads = 0;
        let mut spent = std::time::Duration::ZERO;
        while spent < std::time::Duration::from_secs(3600) {
            wait = next_wait(wait, false);
            spent += wait;
            reads += 1;
        }
        // Every two seconds it would be 1800.
        assert!(reads < 130, "{reads}");
        assert_eq!(wait, CACHE_TTL_QUIET);
        assert_eq!(next_wait(wait, true), CACHE_TTL);
    }

    #[test]
    fn a_checkout_or_an_add_is_noticed_without_running_git() {
        let base = std::env::temp_dir().join(format!("unterm-git-mark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let real = base.join("repo/.git/worktrees/w");
        let inner = base.join("w/src");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(base.join("w/.git"), format!("gitdir: {}\n", real.display())).unwrap();
        std::fs::write(real.join("HEAD"), "ref: refs/heads/a").unwrap();
        let before = mark(&inner);
        assert!(
            before[0].is_some() && before[1].is_none() && before[2].is_none(),
            "{before:?}"
        );
        std::fs::write(real.join("index"), "x").unwrap();
        let after_index = mark(&inner);
        assert_ne!(after_index, before);
        std::fs::create_dir_all(real.join("logs")).unwrap();
        std::fs::write(real.join("logs/HEAD"), "0000 1111 commit\n").unwrap();
        assert_ne!(mark(&inner), after_index);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// "No git" and "not a repository" are different answers. Showing the
    /// second when the first is true sends someone looking for a `.git`
    /// directory that is sitting right there.
    ///
    /// Checked against the catalogue rather than against English words: the
    /// front end is translated, and a test that expects English passes or
    /// fails depending on the machine's language.
    #[test]
    fn a_missing_git_does_not_claim_the_folder_is_untracked() {
        let no_git = Panel::NoGit.heading();
        let untracked = Panel::NotARepository.heading();
        assert_ne!(no_git, untracked);
        assert!(
            no_git.contains(&unterm_services::i18n::t("git.no_git")),
            "{no_git}"
        );
        assert!(
            untracked.contains(&unterm_services::i18n::t("git.not_a_repository")),
            "{untracked}"
        );
    }

    /// And every language actually has both, so neither falls back to the
    /// key itself showing through the interface.
    #[test]
    fn both_answers_are_translated_everywhere() {
        for key in ["git.no_git", "git.not_a_repository", "menu.git_panel"] {
            assert_ne!(
                unterm_services::i18n::t(key),
                key,
                "{key} is missing from the catalogue"
            );
        }
    }

    #[test]
    fn a_status_heading_names_the_branch() {
        let panel = Panel::Status(parse(
            "## main...origin/main [ahead 1]
 M a.rs
",
        ));
        let heading = panel.heading();
        assert!(heading.contains("main"), "{heading}");
        assert!(heading.contains("1 change"), "{heading}");
        assert_eq!(panel.entries().len(), 1);
    }

    #[test]
    fn the_answers_that_are_not_a_status_have_no_entries() {
        assert!(Panel::NoGit.entries().is_empty());
        assert!(Panel::NotARepository.entries().is_empty());
    }

    #[test]
    fn a_clean_repository_reads_as_clean() {
        let status = parse("## main...origin/main\n");
        assert_eq!(status.branch, "main");
        assert_eq!(status.entries.len(), 0);
        assert_eq!(status.summary(), "main  clean");
    }

    #[test]
    fn ahead_and_behind_are_both_read() {
        let status = parse("## main...origin/main [ahead 2, behind 3]\n");
        assert_eq!((status.ahead, status.behind), (2, 3));
        assert!(status.summary().contains("↑2"), "{}", status.summary());
        assert!(status.summary().contains("↓3"), "{}", status.summary());
    }

    #[test]
    fn ahead_alone_does_not_invent_a_behind() {
        let status = parse("## main...origin/main [ahead 1]\n");
        assert_eq!((status.ahead, status.behind), (1, 0));
        assert!(!status.summary().contains('↓'), "{}", status.summary());
    }

    /// A branch with no upstream has no counts, and must not be mistaken for
    /// one that is level with its upstream.
    #[test]
    fn a_branch_with_no_upstream_still_names_itself() {
        let status = parse("## experiment\n");
        assert_eq!(status.branch, "experiment");
        assert_eq!((status.ahead, status.behind), (0, 0));
    }

    /// Detached HEAD is a state people get into by accident, and the panel
    /// exists to tell them.
    #[test]
    fn a_detached_head_says_so_rather_than_naming_a_branch() {
        let status = parse("## HEAD (no branch)\n");
        assert!(status.branch.is_empty());
        assert!(
            status.summary().starts_with("(detached)"),
            "{}",
            status.summary()
        );
    }

    #[test]
    fn changed_paths_keep_their_codes() {
        let status = parse("## main\n M src/lib.rs\n?? notes.txt\nA  added.rs\n");
        assert_eq!(status.entries.len(), 3);
        assert_eq!(status.entries[0].code, "M");
        assert_eq!(status.entries[0].path, "src/lib.rs");
        assert_eq!(status.entries[1].code, "??");
        assert_eq!(status.entries[2].code, "A");
    }

    /// A rename prints both names. The one that exists now is the one to
    /// show: pointing at a path that is gone is a panel telling a lie.
    #[test]
    fn a_rename_shows_where_the_file_is_now() {
        let status = parse("## main\nR  old/name.rs -> new/name.rs\n");
        assert_eq!(status.entries[0].path, "new/name.rs");
    }

    /// Paths with spaces come back quoted; the quotes are git's, not the
    /// file's.
    #[test]
    fn a_quoted_path_loses_its_quotes() {
        let status = parse("## main\n M \"a file.txt\"\n");
        assert_eq!(status.entries[0].path, "a file.txt");
    }

    #[test]
    fn one_change_is_singular_and_two_are_not() {
        let one = parse("## main\n M a.rs\n");
        assert!(one.summary().ends_with("1 change"), "{}", one.summary());
        let two = parse("## main\n M a.rs\n M b.rs\n");
        assert!(two.summary().ends_with("2 changes"), "{}", two.summary());
    }

    /// Nothing at all is a repository with no commits yet, not a crash.
    #[test]
    fn empty_output_is_a_status_rather_than_a_panic() {
        let status = parse("");
        assert_eq!(status, Status::default());
        assert_eq!(status.summary(), "(detached)  clean");
    }

    /// Junk in the middle is skipped, not guessed at: a panel that invents an
    /// entry is worse than one that shows fewer.
    #[test]
    fn a_line_too_short_to_be_an_entry_is_ignored() {
        let status = parse("## main\nx\n M real.rs\n");
        assert_eq!(status.entries.len(), 1);
        assert_eq!(status.entries[0].path, "real.rs");
    }
}

#[cfg(test)]
mod segment_tests {
    use super::*;

    #[test]
    fn a_clean_branch_is_just_its_name() {
        let panel = Panel::Status(Status {
            branch: "master".into(),
            ..Default::default()
        });
        assert_eq!(
            render_segment(&panel),
            format!("{} master", unterm_render::box_glyphs::BRANCH)
        );
    }

    /// The three counts, in the order they matter: what is uncommitted, what
    /// is unpushed, what is unpulled.
    #[test]
    fn changes_and_both_directions_are_all_counted() {
        let panel = Panel::Status(Status {
            branch: "main".into(),
            ahead: 1,
            behind: 2,
            entries: vec![
                Entry {
                    code: "M".into(),
                    path: "a".into(),
                },
                Entry {
                    code: "M".into(),
                    path: "b".into(),
                },
                Entry {
                    code: "??".into(),
                    path: "c".into(),
                },
            ],
        });
        assert_eq!(
            render_segment(&panel),
            format!("{} main *3 +1 -2", unterm_render::box_glyphs::BRANCH)
        );
    }

    #[test]
    fn a_detached_head_says_so_rather_than_showing_a_blank() {
        let panel = Panel::Status(Status {
            branch: String::new(),
            entries: vec![Entry {
                code: "M".into(),
                path: "a".into(),
            }],
            ..Default::default()
        });
        assert!(render_segment(&panel).contains("(detached)"));
    }

    /// A folder that is not a repository, and a machine with no git, both say
    /// nothing here. The bar is for what is true, not for what is missing --
    /// the panel is where that question gets an answer.
    #[test]
    fn nothing_to_say_says_nothing() {
        assert_eq!(render_segment(&Panel::NotARepository), "");
        assert_eq!(render_segment(&Panel::NoGit), "");
        assert_eq!(render_segment(&Panel::Status(Status::default())), "");
    }

    /// A second reading inside the window does not run git again: the bar
    /// refreshes four times a second, and a process each time is a process
    /// each time.
    #[test]
    fn a_second_reading_inside_the_window_is_free() {
        let here = std::env::current_dir().expect("a working directory");
        let first = read_cached(&here);
        let start = std::time::Instant::now();
        let second = read_cached(&here);
        assert_eq!(first, second);
        assert!(
            start.elapsed() < std::time::Duration::from_millis(5),
            "the second reading took {:?}",
            start.elapsed()
        );
    }

    /// And this crate is inside a repository, so what comes back is a status
    /// rather than a refusal.
    #[test]
    fn a_real_repository_reads_as_one() {
        let here = std::env::current_dir().expect("a working directory");
        match read_cached(&here) {
            // Whether it names a branch is not what this asks. A pull
            // request is checked out as a detached merge commit, and
            // `parse_branch` empties the name there on purpose -- so
            // requiring one made every pull-request build red on all three
            // platforms whatever the change was, which is how PR #31 came
            // back red for a defect it did not have. A repository still
            // describes itself when its head is detached; that is the thing
            // being tested, and `summary` is where it says so.
            Panel::Status(status) => assert!(
                !status.summary().is_empty(),
                "a repository describes itself, detached or not"
            ),
            // A machine with no git on PATH cannot be asked to have one.
            Panel::NoGit => {}
            Panel::NotARepository => panic!("this crate is inside a repository"),
        }
    }
}

#[cfg(test)]
mod branch_name_tests {
    use super::*;

    #[test]
    fn a_branch_name_that_fits_is_left_alone() {
        assert_eq!(shorten_branch("master"), "master");
        assert_eq!(shorten_branch("feature/tab-bar"), "feature/tab-bar");
        let exactly = "a".repeat(BRANCH_LIMIT);
        assert_eq!(shorten_branch(&exactly), exactly);
    }

    /// Cut in the middle, because both ends say which branch this is. Cut from
    /// the end, every branch a session opened reads the same.
    #[test]
    fn a_long_branch_name_keeps_both_of_its_ends() {
        let long = "agent/fix-windows-input-instance-stability";
        let short = shorten_branch(long);
        assert_eq!(short.chars().count(), BRANCH_LIMIT);
        assert!(short.starts_with("agent/fix"), "{short}");
        assert!(short.ends_with("stability"), "{short}");
        assert!(short.contains('\u{2026}'), "{short}");
    }

    /// Two branches that share a long prefix still read as two branches.
    #[test]
    fn two_long_branches_do_not_shorten_to_the_same_thing() {
        let first = shorten_branch("agent/fix-windows-input-instance-stability");
        let second = shorten_branch("agent/fix-windows-input-instance-performance");
        assert_ne!(first, second);
    }

    /// And the whole segment stays inside the room a bar can give it, which is
    /// what the branch limit exists for.
    #[test]
    fn the_segment_fits_the_room_a_bar_has() {
        let panel = Panel::Status(Status {
            branch: "agent/fix-windows-input-instance-stability".into(),
            ahead: 12,
            behind: 34,
            entries: (0..99)
                .map(|index| Entry {
                    code: "M".into(),
                    path: format!("file{index}"),
                })
                .collect(),
        });
        let segment = render_segment(&panel);
        assert!(
            crate::statsbar::width_of(&segment) <= 45,
            "the git segment is {} columns: {segment}",
            crate::statsbar::width_of(&segment)
        );
    }
}
