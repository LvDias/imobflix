use shared_kernel::UseCaseError;

pub async fn away_from_requests<T: Send + 'static>(
    calculate: impl FnOnce() -> T + Send + 'static,
) -> Result<T, UseCaseError> {
    tokio::task::spawn_blocking(calculate)
        .await
        .map_err(|error| UseCaseError::Internal(error.to_string()))
}
