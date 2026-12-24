use std::io::{Error, ErrorKind};
use std::time::Duration;

use axum::body::{Body, Bytes};
use futures_util::stream;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout_at};

use crate::application::usecases::own_data::download::OwnDataCopy;

pub const SEND_LIMIT: Duration = Duration::from_secs(5 * 60);
const PIECE: usize = 64 * 1024;

/// The task owns the file and its slot, and gives both back when everything was handed over, when
/// the receiver leaves or at `limit`. The pieces are copied, so none of them keeps the whole file.
pub fn body(copy: OwnDataCopy, limit: Duration) -> Body {
    let OwnDataCopy { archive, slot } = copy;
    let (sender, receiver) = mpsc::channel(1);
    let deadline = Instant::now() + limit;
    tokio::spawn(async move {
        let mut cut = false;
        for piece in archive.chunks(PIECE) {
            let piece = Ok(Bytes::copy_from_slice(piece));
            match timeout_at(deadline, sender.send(piece)).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => break,
                Err(_) => {
                    cut = true;
                    break;
                }
            }
        }
        drop(archive);
        drop(slot);
        if cut {
            let _ = sender.send(Err(Error::from(ErrorKind::TimedOut))).await;
        }
    });
    Body::from_stream(stream::unfold(receiver, |mut receiver| async move {
        let piece = receiver.recv().await?;
        Some((piece, receiver))
    }))
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    use std::sync::Arc;

    use axum::Router;
    use axum::http::header::CONTENT_LENGTH;
    use axum::routing::get;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::time::sleep;
    use uuid::Uuid;

    use super::*;
    use crate::application::copy_slots::CopySlots;

    const SIZE: usize = 21 * 1024 * 1024;
    const LONG: Duration = Duration::from_secs(60);

    struct Scene {
        slots: Arc<CopySlots>,
        person: Uuid,
        client: Option<TcpStream>,
        asked: Instant,
    }

    /// Asks over a real connection and reads only the start of the answer.
    async fn asked(limit: Duration) -> Scene {
        let slots = Arc::new(CopySlots::default());
        let person = Uuid::now_v7();
        let of_the_route = slots.clone();
        let route = get(async move || {
            let copy = OwnDataCopy {
                archive: vec![7; SIZE],
                slot: of_the_route.take(person, "ip").ok().unwrap(),
            };
            ([(CONTENT_LENGTH, SIZE)], body(copy, limit))
        });
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = Router::new().route("/", route);
        tokio::spawn(async move { axum::serve(listener, router).await });
        let mut client = TcpStream::connect(address).await.unwrap();
        let asked = Instant::now();
        let request = b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n";
        client.write_all(request).await.unwrap();
        let mut start = [0; 12];
        client.read_exact(&mut start).await.unwrap();
        assert_eq!(&start, b"HTTP/1.1 200");
        Scene {
            slots,
            person,
            client: Some(client),
            asked,
        }
    }

    impl Scene {
        fn is_free(&self) -> bool {
            self.slots.take(self.person, "ip").is_ok()
        }

        async fn freed_after(&self) -> Duration {
            while !self.is_free() {
                assert!(self.asked.elapsed() < Duration::from_secs(20));
                sleep(Duration::from_millis(5)).await;
            }
            self.asked.elapsed()
        }
    }

    #[tokio::test]
    async fn who_stops_reading_keeps_the_slot_until_the_limit_and_sees_the_file_cut() {
        let limit = Duration::from_millis(800);
        let mut scene = asked(limit).await;
        sleep(limit / 2).await;
        assert!(!scene.is_free());

        assert!(scene.freed_after().await >= limit);

        let mut rest = Vec::new();
        let _ = scene.client.take().unwrap().read_to_end(&mut rest).await;
        assert!(rest.len() < SIZE, "{}", rest.len());
    }

    #[tokio::test]
    async fn who_leaves_gives_the_slot_back_at_once() {
        let mut scene = asked(LONG).await;
        assert!(!scene.is_free());
        drop(scene.client.take());

        assert!(scene.freed_after().await < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn who_reads_everything_gets_the_whole_file_and_gives_the_slot_back() {
        let mut scene = asked(LONG).await;
        let mut rest = Vec::new();
        scene
            .client
            .take()
            .unwrap()
            .read_to_end(&mut rest)
            .await
            .unwrap();

        assert_eq!(rest[rest.len() - SIZE..], vec![7; SIZE]);
        assert!(rest[..rest.len() - SIZE].ends_with(b"\r\n\r\n"));
        assert!(scene.freed_after().await < Duration::from_secs(20));
    }
}
