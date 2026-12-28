use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::extract::{MatchedPath, Request, State};
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::{ClientIp, UseCaseError};
use time::Duration;
use tokio::sync::Semaphore;
use tokio::time::Instant;

use crate::bodies::{AtOnce, Places, Slot};
use crate::sending::Sending;

const PUBLIC: &str = "/api/public/";
const PHOTOS: [&str; 2] = [
    "/api/public/site-photos/{public_key}/{width}",
    "/api/public/site-portraits/{portrait_key}/{width}",
];
const LEADS: &str = "/api/public/sites/{address}/leads";
const MINUTE: std::time::Duration = std::time::Duration::from_secs(60);

/// Of the public routes of the sites. They are in the memory of the API: a row for each visit would cost more than the page.
#[derive(Debug, Clone, Copy)]
pub struct SiteLimits {
    /// Of each address in a minute. One page of a site reads at least twice.
    pub reads: u32,
    pub leads: u32,
    pub photos: u32,
    /// Of everybody together, until the answer starts.
    pub at_once: usize,
    /// Photos on their way. Apart from `at_once`, so that slow visitors never close the pages.
    pub sending: AtOnce,
    pub sending_time: std::time::Duration,
}

impl Default for SiteLimits {
    fn default() -> Self {
        Self {
            reads: 240,
            leads: 120,
            photos: 600,
            at_once: 40,
            sending: AtOnce {
                total: 400,
                per_address: 60,
            },
            sending_time: MINUTE,
        }
    }
}

struct Visits {
    limits: SiteLimits,
    reads: Mutex<Minutes>,
    leads: Mutex<Minutes>,
    photos: Mutex<Minutes>,
    places: Semaphore,
    sending: Arc<Places>,
}

/// How many requests each address made since the first one of its minute.
struct Minutes {
    by_address: HashMap<String, (Instant, u32)>,
    swept_at: Instant,
}

impl Minutes {
    fn new() -> Self {
        Self {
            by_address: HashMap::new(),
            swept_at: Instant::now(),
        }
    }

    fn count(&mut self, address: String, limit: u32, now: Instant) -> Result<(), UseCaseError> {
        if now - self.swept_at >= MINUTE {
            self.by_address
                .retain(|_, (since, _)| now - *since < MINUTE);
            self.swept_at = now;
        }
        let (since, count) = self.by_address.entry(address).or_insert((now, 0));
        if now - *since >= MINUTE {
            (*since, *count) = (now, 0);
        }
        if *count >= limit {
            let left = MINUTE - (now - *since);
            return Err(UseCaseError::RateLimited {
                retry_after: Duration::try_from(left).unwrap_or(Duration::MINUTE),
            });
        }
        *count += 1;
        Ok(())
    }
}

/// Before anything of a site is looked for, so that no request costs a query once its address reached the limit.
pub fn limit(sites: Router, limits: SiteLimits) -> Router {
    let visits = Arc::new(Visits {
        limits,
        reads: Mutex::new(Minutes::new()),
        leads: Mutex::new(Minutes::new()),
        photos: Mutex::new(Minutes::new()),
        places: Semaphore::new(limits.at_once),
        sending: Places::new(limits.sending),
    });
    sites.route_layer(middleware::from_fn_with_state(visits, before_the_site))
}

async fn before_the_site(
    State(visits): State<Arc<Visits>>,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    let Some(path) = path(&request).filter(|path| path.starts_with(PUBLIC)) else {
        return Ok(next.run(request).await);
    };
    let is_lead = path == LEADS;
    let is_photo = is_photo(&request);
    let (minutes, limit) = if is_photo {
        (&visits.photos, visits.limits.photos)
    } else if is_lead {
        (&visits.leads, visits.limits.leads)
    } else {
        (&visits.reads, visits.limits.reads)
    };
    let client = request.extensions().get::<ClientIp>().copied();
    let address = client
        .map(|client| client.limit_subject())
        .unwrap_or_default();
    minutes
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .count(address, limit, Instant::now())?;
    // Its body may take 20 seconds to arrive: a few slow ones would hold every place of who only reads.
    if is_lead {
        return Ok(next.run(request).await);
    }
    let _place = visits
        .places
        .try_acquire()
        .map_err(|_| UseCaseError::RateLimited {
            retry_after: Duration::SECOND,
        })?;
    if !is_photo {
        return Ok(next.run(request).await);
    }
    let slot = Slot::take(&visits.sending, client)?;
    let sending = request.extensions().get::<Sending>().cloned();
    let response = next.run(request).await;
    if let Some(sending) = sending {
        sending.limit(slot, visits.limits.sending_time);
    }
    Ok(response)
}

pub fn is_photo(request: &Request) -> bool {
    path(request).is_some_and(|path| PHOTOS.contains(&path))
}

fn path(request: &Request) -> Option<&str> {
    let path = request.extensions().get::<MatchedPath>();
    path.map(MatchedPath::as_str)
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use axum::body::{Body, Bytes};
    use axum::extract::ConnectInfo;
    use axum::http::{Request, StatusCode};
    use axum::routing::{get, post};
    use futures_util::stream;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::time::{sleep, timeout};
    use tower::ServiceExt;

    use super::*;
    use crate::sending::{self, Connections};

    const PAGE: &str = "/api/public/sites/ana-exemplo";
    const ENDLESS: &str = "/api/public/site-photos/a/320";
    const SHORT: &str = "/api/public/site-portraits/a/320";
    const LONG: &str = "/api/site";
    const LONG_BYTES: usize = 32 * 1024 * 1024;
    const SECOND: std::time::Duration = std::time::Duration::from_secs(1);

    #[test]
    fn each_address_has_its_own_minute() {
        let mut minutes = Minutes::new();
        let start = Instant::now();
        let mut may = |address: &str, seconds: u64| {
            let now = start + std::time::Duration::from_secs(seconds);
            minutes.count(address.into(), 2, now).is_ok()
        };
        let first = [may("a", 0), may("a", 1), may("a", 2), may("b", 2)];
        assert_eq!(first, [true, true, false, true]);
        assert!(!may("a", 59));
        assert!(may("a", 60));
        assert!(may("c", 200));
        assert_eq!(minutes.by_address.len(), 1, "who left takes no memory");
    }

    #[tokio::test]
    async fn many_at_once_wait_and_a_request_for_contact_does_not() {
        let slow = async || tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let sites = Router::new()
            .route("/api/public/sites/{address}", get(slow))
            .route(LEADS, post(slow))
            .route("/api/site", get(slow));
        let limits = SiteLimits {
            at_once: 1,
            ..SiteLimits::default()
        };
        let app = limit(sites, limits);
        let ask = async |method: &str, path: &str| {
            let request = Request::builder().method(method).uri(path);
            let request = request.body(Body::empty()).unwrap();
            app.clone().oneshot(request).await.unwrap().status()
        };
        let page = "/api/public/sites/ana-exemplo";
        let lead = "/api/public/sites/ana-exemplo/leads";
        let answers = tokio::join!(
            ask("GET", page),
            ask("GET", page),
            ask("POST", lead),
            ask("GET", "/api/site"),
        );
        let ok = StatusCode::OK;
        assert_eq!(answers, (ok, StatusCode::TOO_MANY_REQUESTS, ok, ok));
        assert_eq!(ask("GET", page).await, ok, "the place is free again");
    }

    async fn from_the_header(mut request: Request<Body>, next: Next) -> Response {
        let from = request.headers()["x-from"].to_str().unwrap();
        let from = ClientIp::Address([192, 0, 2, from.parse().unwrap()].into());
        request.extensions_mut().insert(from);
        next.run(request).await
    }

    /// Over real connections: what is being tested is what happens while nobody reads.
    async fn served(limits: SiteLimits) -> std::net::SocketAddr {
        let endless = async || {
            let piece = || Ok::<_, Infallible>(Bytes::from_static(&[7; 64 * 1024]));
            Body::from_stream(stream::repeat_with(piece))
        };
        let long = async |ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>| {
            ([("x-peer", peer.to_string())], vec![7u8; LONG_BYTES])
        };
        let sites = Router::new()
            .route(LONG, get(long))
            .route("/api/public/sites/{address}", get(async || "page"))
            .route(PHOTOS[0], get(endless))
            .route(PHOTOS[1], get(async || "photo"));
        let router = limit(sites, limits).layer(middleware::from_fn(from_the_header));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = sending::service(router);
        tokio::spawn(async move { axum::serve(Connections(listener), service).await });
        address
    }

    /// Reads only the status.
    async fn ask(to: std::net::SocketAddr, from: u8, path: &str) -> (String, TcpStream) {
        let mut client = TcpStream::connect(to).await.unwrap();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: x\r\nx-from: {from}\r\nConnection: close\r\n\r\n"
        );
        client.write_all(request.as_bytes()).await.unwrap();
        let mut start = [0; 12];
        client.read_exact(&mut start).await.unwrap();
        (String::from_utf8_lossy(&start[9..]).into(), client)
    }

    async fn once_there_is_a_place(to: std::net::SocketAddr, from: u8, path: &str) -> TcpStream {
        let asked = async {
            loop {
                let (status, client) = ask(to, from, path).await;
                if status == "200" {
                    break client;
                }
                sleep(SECOND / 50).await;
            }
        };
        timeout(SECOND * 20, asked).await.unwrap()
    }

    #[tokio::test]
    async fn photos_that_nobody_reads_end_at_the_limit_and_close_no_page() {
        let limits = SiteLimits {
            at_once: 1,
            sending: AtOnce {
                total: 3,
                per_address: 2,
            },
            sending_time: SECOND * 2,
            ..SiteLimits::default()
        };
        let to = served(limits).await;
        let asked_at = Instant::now();
        let mut unread = Vec::new();
        for (from, path, expected) in [
            (1, ENDLESS, "200"),
            (1, ENDLESS, "200"),
            (1, ENDLESS, "429"),
            (2, ENDLESS, "200"),
            (3, ENDLESS, "503"),
            (1, PAGE, "200"),
            (3, PAGE, "200"),
        ] {
            let (status, client) = ask(to, from, path).await;
            assert_eq!(status, expected, "{from} {path}");
            unread.push(client);
        }

        once_there_is_a_place(to, 1, SHORT).await;

        assert!(asked_at.elapsed() >= limits.sending_time);
        let mut rest = Vec::new();
        let ended = timeout(SECOND * 20, unread[0].read_to_end(&mut rest)).await;
        assert!(ended.is_ok(), "the connection goes on");
    }

    #[tokio::test]
    async fn who_reads_a_photo_or_leaves_gives_the_place_back_before_the_limit() {
        let limits = SiteLimits {
            sending: AtOnce {
                total: 1,
                per_address: 1,
            },
            ..SiteLimits::default()
        };
        let to = served(limits).await;
        let mut client = once_there_is_a_place(to, 1, SHORT).await;
        let mut rest = String::new();
        client.read_to_string(&mut rest).await.unwrap();
        assert!(rest.ends_with("photo"), "{rest}");

        let client = once_there_is_a_place(to, 1, ENDLESS).await;
        assert_eq!(ask(to, 1, SHORT).await.0, "429");
        drop(client);
        once_there_is_a_place(to, 1, SHORT).await;
    }

    #[tokio::test]
    async fn the_limit_of_a_photo_is_not_of_the_next_answer_of_the_same_connection() {
        let limits = SiteLimits {
            sending_time: SECOND,
            ..SiteLimits::default()
        };
        let mut client = TcpStream::connect(served(limits).await).await.unwrap();
        let request = |path: &str| format!("GET {path} HTTP/1.1\r\nHost: x\r\nx-from: 1\r\n");
        let photo = request(SHORT) + "\r\n";
        client.write_all(photo.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        while !answer.ends_with(b"photo") {
            answer.push(client.read_u8().await.unwrap());
        }

        let long = request(LONG) + "Connection: close\r\n\r\n";
        client.write_all(long.as_bytes()).await.unwrap();
        sleep(limits.sending_time * 2).await;

        let mut answer = Vec::new();
        client.read_to_end(&mut answer).await.unwrap();
        assert!(answer.len() > LONG_BYTES, "cut at {}", answer.len());
        let head = String::from_utf8_lossy(&answer[..answer.len() - LONG_BYTES]);
        let peer = format!("x-peer: {}\r\n", client.local_addr().unwrap());
        assert!(head.contains(&peer), "{head}");
    }
}
