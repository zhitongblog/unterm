//! Clipboard work that must never hold the winit event thread.
//!
//! Uses a single persistent worker thread so platform clipboard handles stay
//! alive on Linux X11/Wayland (where dropping the owner clears the selection).

type Job = Box<dyn FnOnce() + Send + 'static>;

fn worker_tx() -> &'static std::sync::mpsc::Sender<Job> {
    static TX: std::sync::OnceLock<std::sync::mpsc::Sender<Job>> = std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        let _ = std::thread::Builder::new()
            .name("unterm-clipboard".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    job();
                }
            });
        tx
    })
}

/// Run one platform clipboard operation away from the UI and return its result
/// through the app's channel.
pub fn run<T, F>(tx: std::sync::mpsc::Sender<T>, operation: F)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let job: Job = Box::new(move || {
        let _ = tx.send(operation());
        crate::mcp_host::wake_loop();
    });
    if worker_tx().send(job).is_err() {
        log::warn!("clipboard worker channel closed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn a_slow_platform_retry_does_not_hold_the_calling_thread() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let started = Instant::now();
        run(tx, move || {
            release_rx.recv().unwrap();
            42
        });
        assert!(started.elapsed() < Duration::from_millis(50));
        assert!(rx.try_recv().is_err());
        release_tx.send(()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), 42);
    }
}
