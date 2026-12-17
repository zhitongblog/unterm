use super::super::session_snapshots;
use super::command::RuntimeCommand;
use crate::SessionSnapshot;
use anyhow::{bail, Result};

pub(in crate::next_core) fn execute_list(command: RuntimeCommand) -> Result<Vec<SessionSnapshot>> {
    match command {
        RuntimeCommand::ListSessions => Ok(session_snapshots::list_current()),
        _ => bail!("runtime session query executor expected list-sessions command"),
    }
}

pub(in crate::next_core) fn execute_get(command: RuntimeCommand) -> Result<SessionSnapshot> {
    match command {
        RuntimeCommand::GetSession { pane_id } => session_snapshots::get_current(pane_id),
        _ => bail!("runtime session query executor expected get-session command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_query_command_shape() {
        let err = execute_list(RuntimeCommand::HealthSnapshot)
            .expect_err("wrong query command should fail");

        assert!(err.to_string().contains("expected list-sessions command"));
    }

    #[test]
    fn get_reports_missing_session() {
        let err =
            execute_get(RuntimeCommand::GetSession { pane_id: 404 }).expect_err("missing session");

        assert!(err.to_string().contains("next-core session 404 not found"));
    }
}
