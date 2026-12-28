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
pub struct AtOnce {
    pub total: usize,
    pub per_address: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyLimits {
    pub small: AtOnce,
    pub large: AtOnce,
    pub seconds: u64,
}

impl Default for BodyLimits {
    fn default() -> Self {
        Self {
            small: AtOnce {
                total: 2_000,
                per_address: 200,
            },
            large: AtOnce {
                total: 400,
                per_address: 30,
            },
            seconds: 20,
        }
    }
}

struct Bodies {
    small: Arc<Places>,
    large: Arc<Places>,
    seconds: u64,
}

/// Small and large bodies have places apart, so an address full of one still sends the other.
impl Bodies {
    fn new(limits: BodyLimits) -> Self {
        Self {
            small: Places::new(limits.small),
            large: Places::new(limits.large),
            seconds: limits.seconds,
        }
    }

    /// A small body says its size before it comes.
    fn places_of(&self, request: &Request) -> Arc<Places> {
        let headers = request.headers();
        let said = headers
            .get(header::CONTENT_LENGTH)
            .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
        let is_small = said.is_some_and(|length| length <= SMALL_BYTES)
            && !headers.contains_key(header::TRANSFER_ENCODING);
        match is_small {
            true => self.small.clone(),
            false => self.large.clone(),
        }
    }
}

pub struct Places {
    limits: AtOnce,
    arriving: Mutex<Arriving>,
}

impl Places {
    pub fn new(limits: AtOnce) -> Arc<Self> {
        Arc::new(Self {
            limits,
            arriving: Mutex::default(),
        })
    }
}

#[derive(Default)]
struct Arriving {
    total: usize,
    per_address: HashMap<String, usize>,
}

/// Of a request, held only while its body arrives, never while the answer is made. Of a photo of a site, held
/// while it is sent.
pub struct Slot {
    places: Arc<Places>,
    address: String,
}

impl Slot {
    pub fn take(places: &Arc<Places>, client: Option<ClientIp>) -> Result<Self, UseCaseError> {
        let address = client.map(|client| client.limit_subject());
        let address = address.unwrap_or_default();
        let mut arriving = places
            .arriving
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let of_the_address = arriving.per_address.get(&address).copied().unwrap_or(0);
        if of_the_address >= places.limits.per_address {
            if client.is_some_and(is_private) {
                tracing::warn!(
                    "a private address reached the limit per address of bodies or of photos"
                );
            }
            return Err(UseCaseError::RateLimited {
                retry_after: RETRY_WHEN_BUSY,
            });
        }
        if arriving.total >= places.limits.total {
            return Err(UseCaseError::Busy {
                retry_after: RETRY_WHEN_BUSY,
            });
        }
        arriving.total += 1;
        arriving
            .per_address
            .insert(address.clone(), of_the_address + 1);
        drop(arriving);
        Ok(Self {
            places: places.clone(),
            address,
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut arriving = self
            .places
            .arriving
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        arriving.total -= 1;
        if let Some(count) = arriving.per_address.get_mut(&self.address) {
            *count -= 1;
            if *count == 0 {
                arriving.per_address.remove(&self.address);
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
    let bodies = Arc::new(Bodies::new(limits));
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
    let seconds = std::time::Duration::from_secs(bodies.seconds);
    let deadline = (!uploads::is_file(&request)).then(|| Instant::now() + seconds);
    let refusal = Refusal::default();
    let watched = Watched {
        places: bodies.places_of(&request),
        client,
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
    places: Arc<Places>,
    client: Option<ClientIp>,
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
        Reading::NotAsked(watched, body) => match Slot::take(&watched.places, watched.client) {
            Ok(slot) => (watched, body, slot),
            Err(refused) => return Some(watched.stop(refused)),
        },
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
