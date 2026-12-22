use std::net::{IpAddr, Ipv6Addr};

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::UseCaseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientIp {
    Address(IpAddr),
    InvalidForwarded,
}

impl ClientIp {
    pub fn limit_subject(&self) -> String {
        match self {
            ClientIp::InvalidForwarded => "invalid-forwarded".to_string(),
            ClientIp::Address(IpAddr::V4(address)) => address.to_string(),
            ClientIp::Address(IpAddr::V6(address)) => {
                let [a, b, c, d, ..] = address.segments();
                Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0).to_string()
            }
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = UseCaseError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<ClientIp>()
            .copied()
            .ok_or_else(|| UseCaseError::Internal("client address is unavailable".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv6_clients_are_limited_by_their_64_bit_network() {
        let subject = |address: &str| ClientIp::Address(address.parse().unwrap()).limit_subject();
        assert_eq!(subject("192.0.2.1"), "192.0.2.1");
        assert_eq!(subject("2001:db8:1:2::1"), subject("2001:db8:1:2:ffff::9"));
        assert_ne!(subject("2001:db8:1:2::1"), subject("2001:db8:1:3::1"));
    }
}
