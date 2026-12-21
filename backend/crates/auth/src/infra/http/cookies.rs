use axum::http::{HeaderMap, HeaderValue, header};
use shared_kernel::UseCaseError;
use time::Duration;

const HOST_PREFIX: &str = "__Host-";

pub fn set_cookie(
    name: &str,
    value: &str,
    lifetime: Duration,
) -> Result<HeaderValue, UseCaseError> {
    HeaderValue::from_str(&format!(
        "{HOST_PREFIX}{name}={value}; Path=/; Max-Age={}; HttpOnly; Secure; SameSite=Lax",
        lifetime.whole_seconds()
    ))
    .map_err(|_| UseCaseError::Internal("invalid cookie value".into()))
}

pub fn read_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(key, value)| (key.strip_prefix(HOST_PREFIX) == Some(name)).then_some(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_are_always_host_only_http_only_secure_and_lax() {
        assert_eq!(
            set_cookie("sign_up", "abc", Duration::days(7)).unwrap(),
            "__Host-sign_up=abc; Path=/; Max-Age=604800; HttpOnly; Secure; SameSite=Lax"
        );
        assert_eq!(
            set_cookie("sign_up", "", Duration::ZERO).unwrap(),
            "__Host-sign_up=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax"
        );
        assert!(set_cookie("sign_up", "a\r\nb", Duration::ZERO).is_err());
    }

    #[test]
    fn reads_a_cookie_by_its_exact_name_from_any_header() {
        let mut headers = HeaderMap::new();
        headers.append(
            header::COOKIE,
            HeaderValue::from_static("sign_up=forged; __Host-a=b"),
        );
        headers.append(
            header::COOKIE,
            HeaderValue::from_static("__Host-sign_up=abc"),
        );

        assert_eq!(read_cookie(&headers, "sign_up"), Some("abc"));
        assert_eq!(read_cookie(&headers, "a"), Some("b"));
        assert_eq!(read_cookie(&headers, "up"), None);
    }
}
