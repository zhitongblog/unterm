use super::{
    lifecycle, process_tree,
    runtime::{self, NextCoreRuntime},
    session_registry, NextCoreScreen,
};
use crate::{SessionSnapshot, SessionWatchSnapshot};
use anyhow::Result;
use parking_lot::Mutex;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

const LIVENESS_PROBE_INTERVAL: Duration = Duration::from_millis(200);

struct SessionProbe {
    snapshot: SessionSnapshot,
    root_pid: Option<u32>,
    screen: Arc<Mutex<NextCoreScreen>>,
    dead: Arc<AtomicBool>,
    dead_reason: Arc<Mutex<Option<String>>>,
    child: Arc<Mutex<Box<dyn portable_pty::Child + Send + Sync>>>,
}

struct WatchProbe {
    id: usize,
    snapshot_dead: bool,
    snapshot_reason: Option<String>,
    screen: Arc<Mutex<NextCoreScreen>>,
    dead: Arc<AtomicBool>,
    dead_reason: Arc<Mutex<Option<String>>>,
    child: Arc<Mutex<Box<dyn portable_pty::Child + Send + Sync>>>,
}

fn liveness_probe_due() -> bool {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock();
    let now = Instant::now();
    if last.map_or(true, |at| now.duration_since(at) >= LIVENESS_PROBE_INTERVAL) {
        *last = Some(now);
        true
    } else {
        false
    }
}

struct ResolvedProbe {
    id: usize,
    became_dead: bool,
    dead_reason: Option<String>,
    cursor: crate::CursorSnapshot,
    scrollback_rows: usize,
    title: Option<String>,
    cwd: Option<String>,
}

fn collect_probes(state: &NextCoreRuntime) -> Vec<SessionProbe> {
    let mut probes = Vec::with_capacity(session_registry::pane_count(state));
    session_registry::for_each_session(state, |session| {
        probes.push(SessionProbe {
            snapshot: session.snapshot.clone(),
            root_pid: session.root_pid,
            screen: Arc::clone(&session.screen),
            dead: Arc::clone(&session.dead),
            dead_reason: Arc::clone(&session.dead_reason),
            child: Arc::clone(&session.child),
        });
    });
    probes
}

fn resolve_probe(probe: &SessionProbe) -> ResolvedProbe {
    let (became_dead, dead_reason) = if probe.snapshot.is_dead {
        (false, probe.snapshot.dead_reason.clone())
    } else if probe.dead.load(Ordering::Acquire) {
        let reason = probe
            .snapshot
            .dead_reason
            .clone()
            .or_else(|| probe.dead_reason.lock().clone())
            .or_else(|| Some("unknown".to_string()));
        (true, reason)
    } else if let Ok(Some(status)) = probe.child.lock().try_wait() {
        let reason = format!("process_exited:{status}");
        *probe.dead_reason.lock() = Some(reason.clone());
        probe.dead.store(true, Ordering::Release);
        (true, Some(reason))
    } else {
        (false, None)
    };

    let (cursor, scrollback_rows, title, reported) = {
        let screen = probe.screen.lock();
        (
            screen.cursor_snapshot(),
            screen.scrollback_rows(),
            screen.title(),
            screen.current_dir(),
        )
    };
    let existing = probe.snapshot.shell.cwd.clone();
    let cwd = process_tree::resolve_cwd(reported, existing, probe.root_pid);

    ResolvedProbe {
        id: probe.snapshot.id,
        became_dead,
        dead_reason,
        cursor,
        scrollback_rows,
        title,
        cwd,
    }
}

fn commit_probes(
    state: &mut NextCoreRuntime,
    resolved: Vec<ResolvedProbe>,
) -> Vec<SessionSnapshot> {
    let mut snapshots = Vec::with_capacity(resolved.len());
    let mut dead_reasons = Vec::new();
    let mut active_went_dead = false;
    for probe in resolved {
        let Some(session) = session_registry::session_mut(state, probe.id).ok() else {
            continue;
        };
        if probe.became_dead && !session.snapshot.is_dead {
            let reason = probe
                .dead_reason
                .clone()
                .or_else(|| session.dead_reason.lock().clone())
                .or_else(|| session.snapshot.dead_reason.clone())
                .unwrap_or_else(|| "unknown".to_string());
            session.snapshot.is_dead = true;
            session.snapshot.dead_reason = Some(reason.clone());
            *session.dead_reason.lock() = Some(reason.clone());
            session.dead.store(true, Ordering::Release);
            dead_reasons.push(reason);
        }
        let mut snapshot = session.snapshot.clone();
        snapshot.cursor = probe.cursor;
        snapshot.scrollback_rows = probe.scrollback_rows;
        if let Some(title) = probe.title {
            snapshot.title = title;
        }
        snapshot.shell.cwd = probe.cwd;
        if snapshot.is_active && snapshot.is_dead {
            active_went_dead = true;
        }
        snapshots.push(snapshot);
    }
    for reason in dead_reasons {
        lifecycle::record_dead_reason(state, reason);
    }
    if active_went_dead {
        let active_id = session_registry::promote_active_to_live(state);
        for snapshot in &mut snapshots {
            snapshot.is_active = Some(snapshot.id) == active_id;
        }
    }
    snapshots
}

fn list_from_probes(probes: Vec<SessionProbe>) -> Vec<ResolvedProbe> {
    probes.iter().map(resolve_probe).collect()
}

#[cfg(test)]
pub(super) fn list(state: &mut NextCoreRuntime) -> Vec<SessionSnapshot> {
    let probes = collect_probes(state);
    let resolved = list_from_probes(probes);
    commit_probes(state, resolved)
}

pub(super) fn list_current() -> Vec<SessionSnapshot> {
    let probes = runtime::with_current(collect_probes);
    let resolved = list_from_probes(probes);
    runtime::with_current_mut(|state| commit_probes(state, resolved))
}

#[cfg(test)]
pub(super) fn get(state: &mut NextCoreRuntime, pane_id: usize) -> Result<SessionSnapshot> {
    list(state)
        .into_iter()
        .find(|session| session.id == pane_id)
        .ok_or_else(|| anyhow::anyhow!("next-core session {pane_id} not found"))
}

pub(super) fn get_current(pane_id: usize) -> Result<SessionSnapshot> {
    list_current()
        .into_iter()
        .find(|session| session.id == pane_id)
        .ok_or_else(|| anyhow::anyhow!("next-core session {pane_id} not found"))
}

pub(super) fn watch_snapshot() -> Vec<SessionWatchSnapshot> {
    let check_liveness = liveness_probe_due();
    let mut probes: Vec<WatchProbe> = Vec::new();
    runtime::with_current(|state| {
        session_registry::for_each_session(state, |session| {
            probes.push(WatchProbe {
                id: session.snapshot.id,
                snapshot_dead: session.snapshot.is_dead,
                snapshot_reason: session.snapshot.dead_reason.clone(),
                screen: Arc::clone(&session.screen),
                dead: Arc::clone(&session.dead),
                dead_reason: Arc::clone(&session.dead_reason),
                child: Arc::clone(&session.child),
            });
        });
    });
    probes
        .into_iter()
        .map(|probe| {
            let mut is_dead = probe.snapshot_dead || probe.dead.load(Ordering::Acquire);
            let mut dead_reason = if is_dead {
                probe
                    .snapshot_reason
                    .clone()
                    .or_else(|| probe.dead_reason.lock().clone())
                    .or_else(|| Some("unknown".to_string()))
            } else {
                None
            };
            if !is_dead && check_liveness {
                if let Ok(Some(status)) = probe.child.lock().try_wait() {
                    let reason = format!("process_exited:{status}");
                    *probe.dead_reason.lock() = Some(reason.clone());
                    probe.dead.store(true, Ordering::Release);
                    is_dead = true;
                    dead_reason = Some(reason);
                }
            }
            let revision = probe.screen.lock().revision();
            SessionWatchSnapshot {
                id: probe.id,
                revision,
                is_dead,
                dead_reason,
            }
        })
        .collect()
}

#[cfg(test)]
pub(super) fn clone_base(state: &NextCoreRuntime, pane_id: usize) -> Result<SessionSnapshot> {
    Ok(session_registry::session(state, pane_id)?.snapshot.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_empty_state_has_no_snapshots() {
        let mut state = NextCoreRuntime::default();

        assert!(list(&mut state).is_empty());
    }

    #[test]
    fn get_reports_missing_session() {
        let mut state = NextCoreRuntime::default();
        let err = get(&mut state, 88).expect_err("missing session should fail");

        assert!(err.to_string().contains("next-core session 88 not found"));
    }

    #[test]
    fn clone_base_reports_missing_session() {
        let state = NextCoreRuntime::default();
        let err = clone_base(&state, 77).expect_err("missing source session should fail");

        assert!(err.to_string().contains("next-core session 77 not found"));
    }

    #[test]
    fn list_moves_active_flag_off_a_session_that_died() {
        let mut state = NextCoreRuntime::default();
        let first = sample_session(1);
        session_registry::insert_created(&mut state, first);
        let mut second = sample_session(2);
        second.snapshot.is_dead = true;
        session_registry::insert_created(&mut state, second);

        let snapshots = list(&mut state);
        let live = snapshots.iter().find(|session| !session.is_dead).unwrap();
        let dead = snapshots.iter().find(|session| session.id == 2).unwrap();

        assert!(dead.is_dead);
        assert!(!dead.is_active);
        assert!(live.is_active);
    }

    fn sample_session(id: usize) -> crate::next_core::NextCoreSession {
        let command = portable_pty::CommandBuilder::new_default_prog();
        crate::next_core::session_runtime::spawn(
            id,
            format!("sample-{id}"),
            80,
            24,
            command,
            None,
            Vec::new(),
            None,
        )
        .expect("spawn session")
    }
}
