use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::body::{Body, BodyDataStream, Bytes, HttpBody};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::header;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use futures_util::{StreamExt, stream};
use shared_kernel::{ClientIp, UseCaseError};
use time::Duration;
use tokio::time::{Instant, timeout_at};

use crate::uploads;

const MAX_BYTES: usize = 256 * 1024;
const SMALL_BYTES: u64 = 16 * 1024;
const RETRY_WHEN_BUSY: Duration = Duration::seconds(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyLimits {
    pub small_at_once: usize,
    pub large_at_once: usize,
    pub large_at_once_per_address: usize,
    pub seconds: u64,
}

impl Default for BodyLimits {
    fn default() -> Self {
        Self {
            small_at_once: 2_000,
            large_at_once: 400,
            large_at_once_per_address: 30,
            seconds: 20,
        }
    }
}

struct Bodies {
    limits: BodyLimits,
    arriving: Mutex<Arriving>,
}

#[derive(Default)]
struct Arriving {
    small: usize,
    large: usize,
    large_per_address: HashMap<String, usize>,
}

/// Held only while the body arrives, never while the answer is made.
struct Slot {
    bodies: Arc<Bodies>,
    size: Size,
}

/// A small body says its size before it comes, and never waits because of the large ones.
#[derive(Clone)]
enum Size {
    Small,
    Large { address: String },
}

impl Size {
    fn of(request: &Request) -> Self {
        let headers = request.headers();
        let said = headers
            .get(header::CONTENT_LENGTH)
            .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
        let is_small = said.is_some_and(|length| length <= SMALL_BYTES)
            && !headers.contains_key(header::TRANSFER_ENCODING);
        if is_small {
            return Self::Small;
        }
        let client = request.extensions().get::<ClientIp>();
        Self::Large {
            address: client.map(ClientIp::limit_subject).unwrap_or_default(),
        }
    }
}

impl Slot {
    fn take(
        bodies: &Arc<Bodies>,
        size: Size,
        client: Option<ClientIp>,
    ) -> Result<Self, UseCaseError> {
        let limits = bodies.limits;
        let mut arriving = bodies
            .arriving
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let busy = UseCaseError::Busy {
            retry_after: RETRY_WHEN_BUSY,
        };
        match &size {
            Size::Small if arriving.small >= limits.small_at_once => return Err(busy),
            Size::Small => arriving.small += 1,
            Size::Large { address } => {
                let of_the_address = arriving.large_per_address.get(address).copied();
                let of_the_address = of_the_address.unwrap_or(0);
                if of_the_address >= limits.large_at_once_per_address {
                    if client.is_some_and(is_private) {
                        tracing::warn!("a private address reached the limit of bodies per address");
                    }
                    return Err(UseCaseError::RateLimited {
                        retry_after: RETRY_WHEN_BUSY,
                    });
                }
                if arriving.large >= limits.large_at_once {
                    return Err(busy);
                }
                arriving.large += 1;
                let of_the_address = of_the_address + 1;
                arriving
                    .large_per_address
                    .insert(address.clone(), of_the_address);
            }
        }
        drop(arriving);
        Ok(Self {
            bodies: bodies.clone(),
            size,
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut arriving = self
            .bodies
            .arriving
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Size::Large { address } = &self.size else {
            arriving.small -= 1;
            return;
        };
        arriving.large -= 1;
        if let Some(count) = arriving.large_per_address.get_mut(address) {
            *count -= 1;
            if *count == 0 {
                arriving.large_per_address.remove(address);
            }
        }
    }
}

fn is_private(client: ClientIp) -> bool {
    match client {
        ClientIp::Address(IpAddr::V4(address)) => address.is_private() || address.is_loopback(),
        ClientIp::Address(IpAddr::V6(address)) => {
            address.is_unique_local() || address.is_loopback()
        }
        ClientIp::InvalidForwarded => false,
    }
}

/// Goes outside everything that reads a body, and inside what resolves the address.
pub fn limit(router: Router, limits: BodyLimits) -> Router {
    let bodies = Arc::new(Bodies {
        limits,
        arriving: Mutex::default(),
    });
    router
        .layer(DefaultBodyLimit::max(MAX_BYTES))
        .layer(middleware::from_fn_with_state(bodies, watch_the_body))
}

/// The body is only asked for when the route reads it, so a refusal that does not need it comes
/// before any limit. What stops the reading replaces the answer of the route, which never had
/// the whole body.
async fn watch_the_body(
    State(bodies): State<Arc<Bodies>>,
    request: Request,
    next: Next,
) -> Response {
    if request.body().is_end_stream() {
        return next.run(request).await;
    }
    let client = request.extensions().get::<ClientIp>().copied();
    let size = Size::of(&request);
    let seconds = std::time::Duration::from_secs(bodies.limits.seconds);
    let deadline = (!uploads::is_file(&request)).then(|| Instant::now() + seconds);
    let refusal = Refusal::default();
    let watched = Watched {
        bodies,
        client,
        size,
        deadline,
        refusal: refusal.clone(),
    };
    let request = request.map(|body| watched.body(body));
    let response = next.run(request).await;
    let refused = refusal
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    match refused {
        Some(refused) => with_cors_of(&response, refused.into_response()),
        None => response,
    }
}

/// The form of a site reads the body after it knows the site, so its answer already says which
/// one may read it.
fn with_cors_of(answer: &Response, mut refused: Response) -> Response {
    for name in [header::ACCESS_CONTROL_ALLOW_ORIGIN, header::VARY] {
        for value in answer.headers().get_all(&name) {
            refused.headers_mut().append(&name, value.clone());
        }
    }
    refused
}

type Refusal = Arc<Mutex<Option<UseCaseError>>>;

struct Watched {
    bodies: Arc<Bodies>,
    client: Option<ClientIp>,
    size: Size,
    deadline: Option<Instant>,
    refusal: Refusal,
}

enum Reading {
    NotAsked(Watched, BodyDataStream),
    Arriving(Watched, BodyDataStream, Slot),
    Stopped,
}

impl Watched {
    fn body(self, body: Body) -> Body {
        let start = Reading::NotAsked(self, body.into_data_stream());
        Body::from_stream(stream::unfold(start, next_piece))
    }

    fn stop(self, refused: UseCaseError) -> (Result<Bytes, axum::Error>, Reading) {
        let error = axum::Error::new(std::io::Error::other(refused.to_string()));
        *self.refusal.lock().unwrap_or_else(PoisonError::into_inner) = Some(refused);
        (Err(error), Reading::Stopped)
    }
}

async fn next_piece(reading: Reading) -> Option<(Result<Bytes, axum::Error>, Reading)> {
    let (watched, mut body, slot) = match reading {
        Reading::NotAsked(watched, body) => {
            let slot = Slot::take(&watched.bodies, watched.size.clone(), watched.client);
            match slot {
                Ok(slot) => (watched, body, slot),
                Err(refused) => return Some(watched.stop(refused)),
            }
        }
        Reading::Arriving(watched, body, slot) => (watched, body, slot),
        Reading::Stopped => return None,
    };
    let piece = match watched.deadline {
        Some(deadline) => timeout_at(deadline, body.next()).await,
        None => Ok(body.next().await),
    };
    match piece {
        Ok(piece) => Some((piece?, Reading::Arriving(watched, body, slot))),
        Err(_) => Some(watched.stop(UseCaseError::BodyTooSlow)),
    }
}
