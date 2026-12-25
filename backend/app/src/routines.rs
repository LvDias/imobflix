use std::sync::Arc;
use std::time::Duration;

use tokio::task::{JoinHandle, JoinSet};
use tokio::time::sleep;

use crate::photo_space::OperatorAlert;

const WAIT: Duration = Duration::from_secs(60);

/// Runs `routine` with a copy of `context`, and again a minute after each time that a panic ends it. One that ends by
/// itself is done. The operation is told of the panic.
pub fn start<C, F>(
    name: &'static str,
    alert: &Arc<OperatorAlert>,
    context: C,
    routine: impl Fn(C) -> F + Send + 'static,
) -> JoinHandle<()>
where
    C: Clone + Send + 'static,
    F: Future<Output = ()> + Send + 'static,
{
    let alert = alert.clone();
    let tell = move || {
        let alert = alert.clone();
        // Apart, so that an e-mail that is late or a defect in it does not hold the routine.
        tokio::spawn(async move {
            if let Err(error) = alert.routine_stopped(name).await {
                tracing::error!(%error, routine = name, "the operation was not told of a routine that stopped");
            }
        });
    };
    start_after(WAIT, name, tell, context, routine)
}

fn start_after<C, F>(
    wait: Duration,
    name: &'static str,
    tell: impl Fn() + Send + 'static,
    context: C,
    routine: impl Fn(C) -> F + Send + 'static,
) -> JoinHandle<()>
where
    C: Clone + Send + 'static,
    F: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        // It stops what runs in it when this task is stopped.
        let mut running = JoinSet::new();
        loop {
            running.spawn(routine(context.clone()));
            match running.join_next().await {
                // Never the error itself: it repeats the message of the panic.
                Some(Err(error)) if error.is_panic() => {
                    tracing::error!(
                        routine = name,
                        "a routine stopped, will start again in a minute"
                    );
                    tell();
                }
                _ => return,
            }
            sleep(wait).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::sync::mpsc;
    use tokio::time::{Instant, timeout};

    use super::*;

    const LONG: Duration = Duration::from_secs(10);

    #[tokio::test]
    async fn a_routine_that_falls_in_its_first_round_runs_the_second_and_stops_when_told() {
        let wait = Duration::from_millis(100);
        let (sender, mut rounds) = mpsc::unbounded_channel();
        let context = (Arc::new(AtomicU32::new(1)), sender);
        let routine = start_after(
            wait,
            "invented",
            || {},
            context,
            |(count, sender)| async move {
                let round = count.fetch_add(1, Ordering::SeqCst);
                sender.send(round).unwrap();
                assert_ne!(round, 1, "the first round falls");
                std::future::pending().await
            },
        );

        assert_eq!(timeout(LONG, rounds.recv()).await.unwrap(), Some(1));
        let fell_at = Instant::now();
        assert_eq!(timeout(LONG, rounds.recv()).await.unwrap(), Some(2));
        assert!(
            fell_at.elapsed() >= wait / 2,
            "it waits before it starts again"
        );

        routine.abort();
        assert!(routine.await.unwrap_err().is_cancelled());
        // Closed, because nobody has the other side any more: what ran in it stopped too.
        assert_eq!(timeout(LONG, rounds.recv()).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_routine_that_ends_by_itself_does_not_start_again() {
        let count = Arc::new(AtomicU32::new(0));
        let routine = start_after(
            Duration::ZERO,
            "invented",
            || panic!("it did not fall"),
            count.clone(),
            |count| async move {
                count.fetch_add(1, Ordering::SeqCst);
            },
        );
        timeout(LONG, routine).await.unwrap().unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }
}
