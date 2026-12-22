use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;
use ipnet::IpNet;
pub use shared_kernel::ClientIp;

use crate::context::AuthContext;

const FORWARDED_FOR: &str = "x-forwarded-for";

pub async fn resolve_client_ip(
    State(context): State<AuthContext>,
    mut request: Request,
    next: Next,
) -> Response {
    if let Some(ConnectInfo(peer)) = request.extensions().get::<ConnectInfo<SocketAddr>>() {
        let client_ip = client_ip(
            peer.ip(),
            request.headers(),
            &context.config.trusted_proxies,
        );
        request.extensions_mut().insert(client_ip);
    }
    next.run(request).await
}

fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted_proxies: &[IpNet]) -> ClientIp {
    let is_trusted = |address: &IpAddr| trusted_proxies.iter().any(|net| net.contains(address));
    let hops: Vec<&[u8]> = headers
        .get_all(FORWARDED_FOR)
        .iter()
        .flat_map(|value| value.as_bytes().split(|byte| *byte == b','))
        .collect();
    let mut client = peer.to_canonical();
    for hop in hops.iter().rev() {
        if !is_trusted(&client) {
            break;
        }
        let address = std::str::from_utf8(hop)
            .ok()
            .and_then(|hop| hop.trim().parse::<IpAddr>().ok());
        match address {
            Some(address) => client = address.to_canonical(),
            None => return ClientIp::InvalidForwarded,
        }
    }
    ClientIp::Address(client)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::HeaderValue;
    use axum::middleware;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;
    use crate::test_support::unreachable_context;

    fn resolve(peer: &str, forwarded: &[impl AsRef<[u8]>]) -> String {
        let mut headers = HeaderMap::new();
        for value in forwarded {
            headers.append(
                FORWARDED_FOR,
                HeaderValue::from_bytes(value.as_ref()).unwrap(),
            );
        }
        let trusted = ["10.0.0.0/8".parse().unwrap(), "fd00::/8".parse().unwrap()];
        client_ip(peer.parse().unwrap(), &headers, &trusted).limit_subject()
    }

    #[test]
    fn the_header_counts_only_when_it_comes_through_the_trusted_proxy() {
        for (peer, forwarded, expected) in [
            ("192.0.2.9", vec![], "192.0.2.9"),
            ("192.0.2.9", vec!["198.51.100.1"], "192.0.2.9"),
            ("10.0.0.2", vec!["198.51.100.1"], "198.51.100.1"),
            ("::ffff:10.0.0.2", vec!["198.51.100.1"], "198.51.100.1"),
            ("fd00::2", vec!["2001:db8::1"], "2001:db8::"),
            ("10.0.0.2", vec![], "10.0.0.2"),
        ] {
            assert_eq!(resolve(peer, &forwarded), expected, "{peer} {forwarded:?}");
        }
    }

    #[test]
    fn a_forged_entry_before_the_proxy_is_ignored() {
        for (forwarded, expected) in [
            (vec!["203.0.113.7, 198.51.100.1"], "198.51.100.1"),
            (vec!["203.0.113.7", "198.51.100.1"], "198.51.100.1"),
            (vec!["10.9.9.9, 198.51.100.1"], "198.51.100.1"),
            (vec!["203.0.113.7, 198.51.100.1, 10.0.0.3"], "198.51.100.1"),
        ] {
            assert_eq!(resolve("10.0.0.2", &forwarded), expected, "{forwarded:?}");
        }
    }

    #[test]
    fn an_invalid_hop_never_counts_as_the_proxy() {
        for forwarded in [
            "203.0.113.7, not-an-address".as_bytes(),
            b"198.51.100.1:4711",
            b"203.0.113.7, \xff\xfe",
            "é".as_bytes(),
            b"",
        ] {
            assert_eq!(
                resolve("10.0.0.2", &[forwarded]),
                "invalid-forwarded",
                "{forwarded:?}"
            );
            assert_eq!(resolve("192.0.2.9", &[forwarded]), "192.0.2.9");
        }
        assert_eq!(
            resolve("10.0.0.2", &[b"\xff\xfe, 198.51.100.1".as_slice()]),
            "198.51.100.1"
        );
    }

    #[tokio::test]
    async fn handlers_receive_the_resolved_address() {
        let router = Router::new()
            .route(
                "/",
                get(async |client_ip: ClientIp| client_ip.limit_subject()),
            )
            .layer(middleware::from_fn_with_state(
                unreachable_context(),
                resolve_client_ip,
            ));
        let request = || {
            Request::get("/")
                .header(FORWARDED_FOR, "203.0.113.7")
                .body(Body::empty())
                .unwrap()
        };
        let mut from_peer = request();
        from_peer
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([192, 0, 2, 9], 4000))));

        let direct = router.clone().oneshot(from_peer).await.unwrap();
        let unknown = router.oneshot(request()).await.unwrap();

        let body = to_bytes(direct.into_body(), usize::MAX).await.unwrap();
        assert_eq!(body, "192.0.2.9");
        assert_eq!(unknown.status().as_u16(), 500);
    }
}
