//! What an answer, or the lack of one, means.

use super::routes::Server;
use serde_json::Value;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq)]
pub enum TradeError {
    /// Nothing is wrong with the request. It may be sent at this moment, from another address if there is one.
    Limited(Instant),
    /// Worth trying again later: no connection, a timeout, a server error.
    Temporary(String),
    /// Trade did not accept this particular request, so repeating it is pointless.
    Rejected(String),
    /// Trade refuses access altogether. Refused requests are counted too, so nothing else may be sent.
    Refused(String),
}

/// A request that did not succeed.
pub(super) struct Failure {
    pub(super) error: TradeError,
    /// The address is to blame, so another one may do better.
    pub(super) address: bool,
}

pub type Response = ureq::http::Response<ureq::Body>;

/// The whole body of an answer, whatever it says.
pub fn receive(mut response: Response) -> Result<String, ureq::Error> {
    response.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string()
}

/// What an answer of this server means.
pub fn judge(server: Server, status: u16, body: String) -> Result<String, TradeError> {
    if (200..300).contains(&status) {
        Ok(body)
    } else {
        Err(error_of(server, status, &body))
    }
}

fn error_of(server: Server, status: u16, body: &str) -> TradeError {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let detail = json["error"]["message"].as_str().map(|m| format!(": {m}")).unwrap_or_default();
    let name = if server == Server::Trade { "trade" } else { "the history of the exchange" };
    let message = format!("{name} answered {status}{detail}");
    match status {
        // The trade site may be all right then, so to open it would explain nothing.
        401 | 403 if server == Server::Other => TradeError::Refused(message),
        401 | 403 => TradeError::Refused(format!("{message}. Open the trade site in a browser to see why")),
        408 | 425 | 429 | 500.. => TradeError::Temporary(message),
        _ => TradeError::Rejected(message),
    }
}

pub(super) fn header<'a>(response: &'a Response, name: &str) -> &'a str {
    response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
}

pub(super) fn offline(error: &ureq::Error) -> TradeError {
    TradeError::Temporary(format!("no connection ({})", reason(error)))
}

pub(super) fn cut_off(error: &ureq::Error) -> TradeError {
    TradeError::Temporary(format!("the response was cut off ({})", reason(error)))
}

/// The request has certainly not reached trade, so it does not count towards the limit.
pub(super) fn not_delivered(error: &ureq::Error) -> bool {
    use std::io::ErrorKind::{ConnectionRefused, PermissionDenied};
    match error {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::ConnectProxyFailed(_) | ureq::Error::NativeTls(_) => true,
        ureq::Error::Timeout(limit) => *limit == ureq::Timeout::Connect,
        ureq::Error::Io(e) => matches!(e.kind(), ConnectionRefused | PermissionDenied) || e.raw_os_error() == Some(NO_SUCH_HOST),
        _ => false,
    }
}

const NO_SUCH_HOST: i32 = 11001; // WSAHOST_NOT_FOUND
const ACCESS_DENIED: i32 = 10013; // WSAEACCES

/// A short reason in words, without the address and the password of the proxy.
pub fn reason(error: &ureq::Error) -> String {
    use std::io::ErrorKind::PermissionDenied;
    match error {
        ureq::Error::HostNotFound => "the address was not found".into(),
        ureq::Error::Io(e) if e.raw_os_error() == Some(NO_SUCH_HOST) => "the address was not found".into(),
        ureq::Error::Io(e) if e.raw_os_error() == Some(ACCESS_DENIED) => "a firewall or a VPN blocks the connection".into(),
        // This one comes from a SOCKS proxy.
        ureq::Error::Io(e) if e.kind() == PermissionDenied => "the proxy does not accept the login".into(),
        ureq::Error::Io(e) => e.kind().to_string(),
        ureq::Error::ConnectionFailed => "could not connect".into(),
        ureq::Error::Timeout(_) => "no answer in time".into(),
        ureq::Error::ConnectProxyFailed(why) if why.contains("407") => "the proxy does not accept the login".into(),
        ureq::Error::ConnectProxyFailed(why) => match why.rsplit(|c: char| !c.is_ascii_digit()).next() {
            Some(status) if status.len() == 3 => format!("the proxy answered {status}"),
            _ => "this is not an HTTP proxy, or it is out of order".into(),
        },
        ureq::Error::Protocol(_) => "this is not an HTTP proxy, or it is out of order".into(),
        ureq::Error::NativeTls(_) => "no secure connection".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_told_apart() {
        assert!(matches!(error_of(Server::Trade, 503, "<html>"), TradeError::Temporary(_)));
        assert!(matches!(error_of(Server::Trade, 429, ""), TradeError::Temporary(_)));
        assert!(matches!(error_of(Server::Trade, 403, "<html>"), TradeError::Refused(_)));
        assert_eq!(
            error_of(Server::Trade, 400, r#"{"error":{"code":2,"message":"Invalid query"}}"#),
            TradeError::Rejected("trade answered 400: Invalid query".into())
        );
    }

    #[test]
    fn a_firewall_is_not_taken_for_a_proxy() {
        use std::io::{Error, ErrorKind};
        let blocked = ureq::Error::Io(Error::from_raw_os_error(ACCESS_DENIED));
        assert_eq!(reason(&blocked), "a firewall or a VPN blocks the connection");
        let login = ureq::Error::Io(Error::new(ErrorKind::PermissionDenied, "socks"));
        assert_eq!(reason(&login), "the proxy does not accept the login");
    }
}
