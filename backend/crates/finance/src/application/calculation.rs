use std::sync::LazyLock;
use std::thread::available_parallelism;

use shared_kernel::UseCaseError;
use tokio::sync::Semaphore;
use tracing::Span;

static SLOTS: LazyLock<Semaphore> = LazyLock::new(|| {
    let cores = available_parallelism().map_or(1, |cores| cores.get());
    Semaphore::new((cores / 2).max(1))
});

pub async fn away_from_requests<T: Send + 'static>(
    calculate: impl FnOnce() -> T + Send + 'static,
) -> Result<T, UseCaseError> {
    run(&SLOTS, calculate).await
}

async fn run<T: Send + 'static>(
    slots: &'static Semaphore,
    calculate: impl FnOnce() -> T + Send + 'static,
) -> Result<T, UseCaseError> {
    let slot = slots
        .acquire()
        .await
        .map_err(|error| UseCaseError::Internal(error.to_string()))?;
    let span = Span::current();
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        span.in_scope(calculate)
    })
    .await
    // Never the error itself: it repeats the message of a panic, which may have an amount.
    .map_err(|_| UseCaseError::Internal("the calculation stopped".into()))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use tokio::time::timeout;

    use super::*;

    #[tokio::test]
    async fn a_calculation_waits_for_the_one_before_even_when_its_request_is_gone() {
        static ONE: Semaphore = Semaphore::const_new(1);
        let (started, has_started) = mpsc::channel();
        let (finish, may_finish) = mpsc::channel::<()>();
        let first = tokio::spawn(run(&ONE, move || {
            started.send(()).unwrap();
            may_finish.recv().unwrap();
        }));
        tokio::task::spawn_blocking(move || has_started.recv().unwrap())
            .await
            .unwrap();
        first.abort();
        assert!(first.await.unwrap_err().is_cancelled());

        let mut second = Box::pin(run(&ONE, || 2));
        let waiting = timeout(Duration::from_millis(50), &mut second).await;
        assert!(waiting.is_err());
        finish.send(()).unwrap();
        assert_eq!(second.await.unwrap(), 2);
    }

    #[tokio::test]
    async fn what_a_calculation_that_falls_had_in_hand_is_not_in_its_error() {
        let fallen = away_from_requests(|| -> i64 { panic!("R$ 1234") }).await;
        let UseCaseError::Internal(text) = fallen.unwrap_err() else {
            panic!("another error");
        };
        assert_eq!(text, "the calculation stopped");
    }
}
