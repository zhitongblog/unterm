use super::{
    activity::SessionIoActivity, pty_io, recording_output, terminal_queries, NextCoreRecording,
    NextCoreScreen, MAX_OUTPUT_BYTES,
};
use parking_lot::Mutex;
use std::{
    io::Write,
    sync::{mpsc::SyncSender, Arc},
    time::Instant,
};

pub(super) struct OutputHandles<'a> {
    pub(super) output: &'a Arc<Mutex<pty_io::OutputLog>>,
    pub(super) screen: &'a Arc<Mutex<NextCoreScreen>>,
    pub(super) recording: &'a Arc<Mutex<Option<NextCoreRecording>>>,
    pub(super) activity: &'a Arc<Mutex<SessionIoActivity>>,
    pub(super) writer: &'a Arc<Mutex<Box<dyn Write + Send>>>,
    pub(super) reply_tx: Option<&'a SyncSender<Vec<u8>>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct OutputApplyStats {
    pub(super) input_bytes: usize,
    pub(super) terminal_response_bytes: usize,
    pub(super) recorded: bool,
}

pub(super) fn apply_chunk(
    handles: OutputHandles<'_>,
    chunk: &str,
    pending_terminal_query: &mut String,
) -> OutputApplyStats {
    let chunk = pty_io::strip_powershell_startup_noise(chunk);
    let chunk = chunk.as_ref();
    let started_at = Instant::now();
    {
        handles.output.lock().append(chunk, MAX_OUTPUT_BYTES);
    }

    {
        let mut screen = handles.screen.lock();
        screen.feed(chunk);
        let mut replies = terminal_queries::collect_with_pending(
            chunk,
            &screen,
            pending_terminal_query,
        );
        // Picture commands answer from inside the parser (kitty's `OK` and
        // errors): sent after the chunk that asked, like the queries above.
        replies.extend_from_slice(&screen.take_replies());
        drop(screen);
        let mut terminal_response_bytes = 0;
        if !replies.is_empty() {
            if let Some(reply_tx) = handles.reply_tx {
                // Never block the PTY reader thread writing back into ConPTY's
                // input pipe; a full pipe would deadlock with ConPTY waiting
                // for this same thread to drain the output pipe.
                let len = replies.len();
                if reply_tx.try_send(replies).is_ok() {
                    terminal_response_bytes = len;
                }
            } else {
                let mut writer = handles.writer.lock();
                if writer.write_all(&replies).and_then(|_| writer.flush()).is_ok() {
                    terminal_response_bytes = replies.len();
                }
            }
        }

        let recorded = if let Some(recording) = handles.recording.lock().as_mut() {
            recording_output::append_now(recording, chunk);
            true
        } else {
            false
        };
        handles.activity.lock().mark_output(
            chunk.len(),
            terminal_response_bytes,
            recorded,
            started_at.elapsed(),
        );

        OutputApplyStats {
            input_bytes: chunk.len(),
            terminal_response_bytes,
            recorded,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;

    struct SharedWriter {
        bytes: Arc<Mutex<Vec<u8>>>,
    }

    impl Write for SharedWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.bytes.lock().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn apply_chunk_updates_output_screen_activity_and_queries() {
        let output = Arc::new(Mutex::new(pty_io::OutputLog::default()));
        let screen = Arc::new(Mutex::new(NextCoreScreen::new(80, 24)));
        let recording = Arc::new(Mutex::new(None));
        let activity = Arc::new(Mutex::new(SessionIoActivity::new()));
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let writer: Arc<Mutex<Box<dyn Write + Send>>> =
            Arc::new(Mutex::new(Box::new(SharedWriter {
                bytes: Arc::clone(&bytes),
            })));
        let mut pending = String::new();

        let stats = apply_chunk(
            OutputHandles {
                output: &output,
                screen: &screen,
                recording: &recording,
                activity: &activity,
                writer: &writer,
                reply_tx: None,
            },
            "hello\x1b[6n",
            &mut pending,
        );

        assert_eq!(output.lock().text.as_str(), "hello\x1b[6n");
        assert_eq!(screen.lock().snapshot_viewport_lines()[0], "hello");
        assert_eq!(bytes.lock().as_slice(), b"\x1b[1;6R");
        assert_eq!(
            activity.lock().output.as_ref().unwrap().total_bytes,
            "hello\x1b[6n".len() as u64
        );
        assert_eq!(
            stats,
            OutputApplyStats {
                input_bytes: "hello\x1b[6n".len(),
                terminal_response_bytes: 6,
                recorded: false,
            }
        );
    }

    #[test]
    fn apply_chunk_with_full_reply_channel_does_not_block_reader() {
        let output = Arc::new(Mutex::new(pty_io::OutputLog::default()));
        let screen = Arc::new(Mutex::new(NextCoreScreen::new(80, 24)));
        let recording = Arc::new(Mutex::new(None));
        let activity = Arc::new(Mutex::new(SessionIoActivity::new()));
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let writer: Arc<Mutex<Box<dyn Write + Send>>> =
            Arc::new(Mutex::new(Box::new(SharedWriter {
                bytes: Arc::clone(&bytes),
            })));
        let (tx, _rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(1);
        tx.try_send(b"full".to_vec()).unwrap();
        let mut pending = String::new();

        let stats = apply_chunk(
            OutputHandles {
                output: &output,
                screen: &screen,
                recording: &recording,
                activity: &activity,
                writer: &writer,
                reply_tx: Some(&tx),
            },
            "hi\x1b[6n",
            &mut pending,
        );

        assert_eq!(stats.terminal_response_bytes, 0);
        assert_eq!(screen.lock().snapshot_viewport_lines()[0], "hi");
    }
}
