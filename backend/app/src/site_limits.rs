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
    /// Of everybody together.
    pub at_once: usize,
}

impl Default for SiteLimits {
    fn default() -> Self {
        Self {
            reads: 240,
            leads: 120,
            photos: 600,
            at_once: 40,
        }
    }
}

struct Visits {
    limits: SiteLimits,
    reads: Mutex<Minutes>,
    leads: Mutex<Minutes>,
    photos: Mutex<Minutes>,
    places: Semaphore,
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
    let (minutes, limit) = if is_photo(&request) {
        (&visits.photos, visits.limits.photos)
    } else if is_lead {
        (&visits.leads, visits.limits.leads)
    } else {
        (&visits.reads, visits.limits.reads)
    };
    let client = request.extensions().get::<ClientIp>();
    let address = client.map(ClientIp::limit_subject).unwrap_or_default();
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
    Ok(next.run(request).await)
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
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use axum::routing::{get, post};
    use tower::ServiceExt;

    use super::*;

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
}
