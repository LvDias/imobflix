use std::sync::LazyLock;
use std::thread::available_parallelism;

use shared_kernel::UseCaseError;
use tokio::sync::Semaphore;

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
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        calculate()
    })
    .await
    .map_err(|error| UseCaseError::Internal(error.to_string()))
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
}
