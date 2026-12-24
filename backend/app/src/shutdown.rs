use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;
use tokio::time::sleep;

/// Below the 10 seconds after which Docker kills the container.
pub const LIMIT: Duration = Duration::from_secs(8);

/// Turns true when the process is asked to stop. An answer that may take longer than `LIMIT`
/// has to follow it and end by itself.
pub type Stopping = watch::Receiver<bool>;

/// From here on SIGTERM and SIGINT no longer end the process: `serve` does.
pub fn on_signal() -> io::Result<Stopping> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let (sender, stopping) = watch::channel(false);
    tokio::spawn(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        tracing::info!("stopping");
        sender.send_replace(true);
    });
    Ok(stopping)
}

/// Accepts nothing new once `stopping`, and waits up to `limit` for what is running.
pub async fn serve(
    listener: TcpListener,
    router: Router,
    stopping: Stopping,
    limit: Duration,
) -> io::Result<()> {
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    let server = axum::serve(listener, service).with_graceful_shutdown(stopped(stopping.clone()));
    tokio::select! {
        served = server => served,
        () = async { stopped(stopping).await; sleep(limit).await } => {
            tracing::warn!("stopped with requests still running");
            Ok(())
        }
    }
}

async fn stopped(mut stopping: Stopping) {
    let _ = stopping.wait_for(|stopping| *stopping).await;
}

#[cfg(test)]
mod tests {
    use axum::routing::get;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpStream;
    use tokio::time::Instant;

    use super::*;

    #[tokio::test]
    async fn a_request_without_end_and_a_silent_connection_do_not_hold_the_stop() {
        let limit = Duration::from_millis(300);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (sender, stopping) = watch::channel(false);
        let router = Router::new().route("/", get(std::future::pending::<()>));
        let server = tokio::spawn(serve(listener, router, stopping, limit));
        let _silent = TcpStream::connect(addr).await.unwrap();
        let mut asking = TcpStream::connect(addr).await.unwrap();
        asking
            .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .unwrap();
        sleep(Duration::from_millis(100)).await;
        assert!(!server.is_finished());

        let asked_at = Instant::now();
        sender.send_replace(true);
        server.await.unwrap().unwrap();

        assert!(asked_at.elapsed() >= limit);
        assert!(asked_at.elapsed() < limit * 5);
        assert!(TcpStream::connect(addr).await.is_err());
    }
}
