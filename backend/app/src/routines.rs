use std::sync::Arc;
use std::time::Duration;

use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Instant, sleep};

use crate::photo_space::OperatorAlert;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);

/// How long to wait after each time that a routine stops. It doubles, because some routines do a part of their work and
/// count on their own pause before the next one.
struct Waits {
    next: Duration,
    longest: Duration,
}

impl Waits {
    fn up_to(longest: Duration) -> Self {
        Self {
            next: MINUTE,
            longest,
        }
    }

    fn after(&mut self, ran_for: Duration) -> Duration {
        let wait = if ran_for >= HOUR { MINUTE } else { self.next };
        self.next = (wait * 2).min(self.longest);
        wait
    }
}

/// Runs `routine` with a copy of `context`, and again after each time that a panic ends it: a minute later, and twice as
/// long each time in a row, up to an hour. One that ends by itself is done. The operation is told of the panic.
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
    start_telling(Waits::up_to(HOUR), name, alert, context, routine)
}

/// As `start`, but always a minute later: for the queue of the events, which everything waits for and which has a pace
/// of its own for each event.
pub fn start_always_in_a_minute<C, F>(
    name: &'static str,
    alert: &Arc<OperatorAlert>,
    context: C,
    routine: impl Fn(C) -> F + Send + 'static,
) -> JoinHandle<()>
where
    C: Clone + Send + 'static,
    F: Future<Output = ()> + Send + 'static,
{
    start_telling(Waits::up_to(MINUTE), name, alert, context, routine)
}

fn start_telling<C, F>(
    waits: Waits,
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
    start_after(waits, name, tell, context, routine)
}

fn start_after<C, F>(
    mut waits: Waits,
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
            let started_at = Instant::now();
            running.spawn(routine(context.clone()));
            match running.join_next().await {
                // Never the error itself: it repeats the message of the panic.
                Some(Err(error)) if error.is_panic() => {
                    let wait = waits.after(started_at.elapsed());
                    tracing::error!(
                        routine = name,
                        wait_seconds = wait.as_secs(),
                        "a routine stopped, will start again"
                    );
                    tell();
                    sleep(wait).await;
                }
                _ => return,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::sync::mpsc;
    use tokio::time::timeout;

    use super::*;

    const LONG: Duration = Duration::from_secs(10);

    fn always(wait: Duration) -> Waits {
        Waits {
            next: wait,
            longest: wait,
        }
    }

    #[test]
    fn the_wait_doubles_up_to_an_hour_and_starts_over_after_an_hour_running() {
        let minutes = |waits: &mut Waits, ran_for: Duration| waits.after(ran_for).as_secs() / 60;
        let mut waits = Waits::up_to(HOUR);
        let in_a_row = [0; 8].map(|_| minutes(&mut waits, HOUR - MINUTE));
        assert_eq!(in_a_row, [1, 2, 4, 8, 16, 32, 60, 60]);
        assert_eq!(minutes(&mut waits, HOUR), 1);
        assert_eq!(minutes(&mut waits, Duration::ZERO), 2);

        let mut events = Waits::up_to(MINUTE);
        let in_a_row = [0; 8].map(|_| minutes(&mut events, Duration::ZERO));
        assert_eq!(in_a_row, [1; 8]);
    }

    #[tokio::test]
    async fn a_routine_that_falls_in_its_first_round_runs_the_second_and_stops_when_told() {
        let wait = Duration::from_millis(100);
        let (sender, mut rounds) = mpsc::unbounded_channel();
        let context = (Arc::new(AtomicU32::new(1)), sender);
        let routine = start_after(
            always(wait),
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
            always(Duration::ZERO),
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
