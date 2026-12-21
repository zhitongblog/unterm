use super::super::{session_creation, session_registry, session_runtime};
use super::{command::RuntimeCommand, with_current_mut};
use crate::SessionSnapshot;
use anyhow::{bail, Result};

pub(in crate::next_core) fn execute_create(command: RuntimeCommand) -> Result<SessionSnapshot> {
    match command {
        RuntimeCommand::CreateSession(request) => session_creation::create(*request),
        _ => bail!("runtime session executor expected create-session command"),
    }
}

pub(in crate::next_core) fn execute_split(command: RuntimeCommand) -> Result<SessionSnapshot> {
    match command {
        RuntimeCommand::SplitSession(request) => session_creation::split(request),
        _ => bail!("runtime session executor expected split-session command"),
    }
}

pub(in crate::next_core) fn execute_mutation(command: RuntimeCommand) -> Result<()> {
    match command {
        RuntimeCommand::FocusSession { pane_id } => {
            with_current_mut(|state| session_registry::focus(state, pane_id))
        }
        RuntimeCommand::ResizeSession {
            pane_id,
            cols,
            rows,
        } => {
            let master = with_current_mut(|state| {
                let session = session_registry::session_mut(state, pane_id)?;
                session_runtime::prepare_resize_session(session, cols, rows)
            })?;
            session_runtime::apply_pty_resize(&master, cols, rows)
        }
        RuntimeCommand::SetSplitRatio {
            pane_id,
            first_ratio,
        } => with_current_mut(|state| {
            let session = session_registry::session_mut(state, pane_id)?;
            // Clamped here as well as in the layout: this arrives from a
            // front end, and a ratio of 0 restores a pane with no cells.
            session.snapshot.split_ratio = Some(first_ratio.clamp(0.05, 0.95));
            Ok(())
        }),
        RuntimeCommand::DestroySession { pane_id } => {
            let session = with_current_mut(|state| session_registry::destroy(state, pane_id))?;
            // Terminate, reap (preventing Unix zombies), and drop the PTY
            // master (`ClosePseudoConsole` on Windows) off-thread so a stuck
            // conhost or slow kill can never wedge `NextCoreRuntime` or the GUI.
            let _ = std::thread::Builder::new()
                .name(format!("pty-teardown-{pane_id}"))
                .spawn(move || {
                    {
                        let mut child = session.child.lock();
                        child.kill().ok();
                        let _ = child.try_wait();
                    }
                    drop(session);
                });
            Ok(())
        }
        _ => bail!("runtime session executor expected focus/resize/ratio/destroy command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_lifecycle_command_shape() {
        let err = execute_mutation(RuntimeCommand::HealthSnapshot)
            .expect_err("wrong command shape should fail");

        assert!(err
            .to_string()
            .contains("expected focus/resize/ratio/destroy"));
    }

    #[test]
    fn rejects_wrong_create_command_shape() {
        let err = execute_create(RuntimeCommand::HealthSnapshot)
            .expect_err("wrong create command shape should fail");

        assert!(err.to_string().contains("expected create-session command"));
    }

    #[test]
    fn rejects_wrong_split_command_shape() {
        let err = execute_split(RuntimeCommand::HealthSnapshot)
            .expect_err("wrong split command shape should fail");

        assert!(err.to_string().contains("expected split-session command"));
    }

    #[test]
    fn reports_missing_session_from_registry() {
        let err = execute_mutation(RuntimeCommand::FocusSession { pane_id: 404 })
            .expect_err("missing pane should fail");

        assert!(err.to_string().contains("next-core session 404 not found"));
    }
}
