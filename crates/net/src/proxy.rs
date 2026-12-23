//! What the user writes in the proxy settings.

use super::percent::{decode, encode};
use std::collections::HashSet;
use ureq::ProxyProtocol;

/// One line of the proxy settings.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Proxy(Proxy),
    /// A link to a text file with a proxy on every line.
    List(String),
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Proxy {
    protocol: ProxyProtocol,
    host: String,
    port: u16,
    /// The name and the password.
    login: Option<(String, String)>,
}

/// The password never gets into a message or a log.
impl std::fmt::Debug for Proxy {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.name())
    }
}

const FORMAT: &str = "Write it as host:port, host:port:user:password or socks5://user:password@host:port";

impl Source {
    /// The error is a sentence for the settings page.
    pub fn parse(line: &str) -> Result<Self, &'static str> {
        let line = line.trim();
        if let Some((scheme, rest)) = line.split_once("://") {
            let path = rest.split_once('/').map_or("", |(_, path)| path);
            if scheme.to_lowercase().starts_with("http") && !path.is_empty() {
                return match line.parse::<ureq::http::Uri>() {
                    Ok(uri) if uri.host().is_some() => Ok(Self::List(line.to_string())),
                    _ => Err("This is not a complete link"),
                };
            }
        }
        Proxy::parse(line).map(Self::Proxy)
    }

    /// What the interface calls it. Links and passwords are secrets, so neither is shown.
    pub fn name(&self) -> String {
        match self {
            Self::Proxy(proxy) => proxy.name(),
            Self::List(link) => link.parse::<ureq::http::Uri>().ok().and_then(|u| u.host().map(str::to_string)).unwrap_or_default(),
        }
    }

    /// How it is written to the settings, always in the same way.
    pub fn text(&self) -> String {
        match self {
            Self::Proxy(proxy) => proxy.text(),
            Self::List(link) => link.clone(),
        }
    }
}

impl Proxy {
    fn parse(line: &str) -> Result<Self, &'static str> {
        let (protocol, rest) = match line.split_once("://") {
            Some((scheme, rest)) => (protocol(scheme).ok_or("Only HTTP and SOCKS proxies are supported")?, rest),
            None => (ProxyProtocol::Http, line),
        };
        let rest = rest.trim_end_matches('/');
        if rest.is_empty() || rest.contains(char::is_whitespace) {
            return Err(FORMAT);
        }
        let encoded = line.contains("://");
        let parts: Vec<&str> = rest.splitn(4, ':').collect();
        // user:password@host:port, where the password itself may contain any of these signs. So may the
        // login in host:port:user:password, which is told by its beginning.
        let address_first = |parts: &[&str]| parts.len() == 4 && parts[0].contains('.') && address_of(&parts[..2].join(":")).is_some();
        if let Some((login, address)) = rest.rsplit_once('@').filter(|_| encoded || !address_first(&parts)) {
            if let Some((host, port)) = address_of(address) {
                let (user, password) = login.split_once(':').unwrap_or((login, ""));
                let decode = |s: &str| if encoded { decode(s) } else { Some(s.to_string()) };
                let login = decode(user).zip(decode(password)).ok_or(FORMAT)?;
                return Ok(Self { protocol, host, port, login: Some(login) });
            }
        }
        if let Some((host, port)) = address_of(rest) {
            return Ok(Self { protocol, host, port, login: None });
        }
        // host:port:user:password, the way most sellers write it, or the other way round
        let [a, b, c, d] = parts[..] else { return Err(FORMAT) };
        let (address, login) = match (address_of(&format!("{a}:{b}")), address_of(&format!("{c}:{d}"))) {
            // A name with a number for a password looks like an address too, but has no dot.
            (Some(first), Some(last)) if !first.0.contains('.') && last.0.contains('.') => (last, (a, b)),
            (Some(first), _) => (first, (c, d)),
            (None, Some(last)) => (last, (a, b)),
            _ => return Err(FORMAT),
        };
        Ok(Self { protocol, host: address.0, port: address.1, login: Some((login.0.into(), login.1.into())) })
    }

    pub(super) fn name(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    pub(super) fn text(&self) -> String {
        let login = match &self.login {
            Some((user, password)) => format!("{}:{}@", encode(user), encode(password)),
            None => String::new(),
        };
        format!("{}://{login}{}", scheme(self.protocol), self.name())
    }

    /// Several logins at one address usually lead to different ones, so the login is a part of the name.
    pub(super) fn full_name(&self) -> String {
        match &self.login {
            Some((user, _)) => format!("{} ({user})", self.name()),
            None => self.name(),
        }
    }

    pub(super) fn connect(&self) -> Result<ureq::Proxy, ureq::Error> {
        // The proxy looks the address of trade up itself, except where the protocol cannot do that.
        let mut builder = ureq::Proxy::builder(self.protocol).host(&self.host).port(self.port);
        if let Some((user, password)) = &self.login {
            builder = builder.username(user).password(password);
        }
        builder.build()
    }
}

fn protocol(scheme: &str) -> Option<ProxyProtocol> {
    Some(match scheme.to_lowercase().as_str() {
        "http" => ProxyProtocol::Http,
        "https" => ProxyProtocol::Https,
        "socks4" => ProxyProtocol::Socks4,
        "socks4a" => ProxyProtocol::Socks4A,
        // Plain socks5 would look the address of trade up here and tell the provider about it.
        "socks" | "socks5" | "socks5h" => ProxyProtocol::Socks5h,
        _ => return None,
    })
}

fn scheme(protocol: ProxyProtocol) -> &'static str {
    match protocol {
        ProxyProtocol::Https => "https",
        ProxyProtocol::Socks4 => "socks4",
        ProxyProtocol::Socks4A => "socks4a",
        ProxyProtocol::Socks5 | ProxyProtocol::Socks5h => "socks5",
        _ => "http",
    }
}

/// `host:port` or `[::1]:port`.
fn address_of(text: &str) -> Option<(String, u16)> {
    let (host, port) = text.rsplit_once(':')?;
    let port = port.parse().ok().filter(|p| *p > 0)?;
    let bare = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
    let valid = match bare {
        Some(ip) => ip.parse::<std::net::Ipv6Addr>().is_ok(),
        None => !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')),
    };
    valid.then(|| (host.to_string(), port))
}

/// Reads a pasted list. Returns the good lines without repetitions, and the bad ones with the reason
/// why the first of them is bad.
pub fn read_sources(text: &str) -> (Vec<Source>, Vec<String>, Option<&'static str>) {
    let (mut good, mut bad, mut why) = (Vec::new(), Vec::new(), None);
    let mut known = HashSet::new(); // public lists have thousands of lines
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        match Source::parse(line) {
            Ok(source) => {
                if known.insert(source.clone()) {
                    good.push(source);
                }
            }
            Err(reason) => {
                why.get_or_insert(reason);
                bad.push(line.to_string());
            }
        }
    }
    (good, bad, why)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proxy(line: &str) -> Proxy {
        match Source::parse(line) {
            Ok(Source::Proxy(proxy)) => proxy,
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn proxies_are_read_the_way_people_write_them() {
        for (line, text) in [
            ("10.0.0.1:8080", "http://10.0.0.1:8080"),
            ("10.0.0.1:8080:me:secret", "http://me:secret@10.0.0.1:8080"),
            ("me:secret:10.0.0.1:8080", "http://me:secret@10.0.0.1:8080"),
            ("me:12345:gate.example.com:8080", "http://me:12345@gate.example.com:8080"),
            ("me:p@ss:w%rd@gate.example.com:80", "http://me:p%40ss%3Aw%25rd@gate.example.com:80"),
            (" SOCKS5://me:p%40ss@gate.example.com:1080/ ", "socks5://me:p%40ss@gate.example.com:1080"),
            ("socks4://10.0.0.1:1080", "socks4://10.0.0.1:1080"),
            ("[::1]:3128", "http://[::1]:3128"),
            ("10.0.0.1:8080:me@mail.com:secret", "http://me%40mail.com:secret@10.0.0.1:8080"),
            ("10.0.0.1:8080:me@mail.com:12345", "http://me%40mail.com:12345@10.0.0.1:8080"),
            ("localhost:8080:me:p@ss", "http://me:p%40ss@localhost:8080"),
            ("me:12345:x@gate.example.com:80", "http://me:12345%3Ax@gate.example.com:80"),
        ] {
            assert_eq!(proxy(line).text(), text);
            assert_eq!(proxy(text), proxy(line), "read back");
            assert!(proxy(line).connect().is_ok(), "{line}");
        }
        for bad in ["", "host", "host:0", "host:99999", "ftp://host:21", "two words:80", "http://", "a:b:c:d", "a:b:c"] {
            assert!(Source::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn passwords_and_links_are_never_shown() {
        let source = Source::parse("me:secret@10.0.0.1:80").unwrap();
        assert_eq!((source.name().as_str(), format!("{source:?}").contains("secret")), ("10.0.0.1:80", false));
        let list = Source::parse("https://proxies.example.com/list/token123?plan=1").unwrap();
        assert_eq!((&list, list.name().as_str()), (&Source::List(list.text()), "proxies.example.com"));
    }

    #[test]
    fn a_pasted_list_keeps_only_the_lines_to_correct() {
        let (good, bad, why) = read_sources("10.0.0.1:80:me:secret\r\n\r\n# mine\n10.0.0.1:80:me:secret\nwrong line\n10.0.0.2:80\n");
        assert_eq!((good.len(), bad, why), (2, vec!["wrong line".to_string()], Some(FORMAT)));
    }
}
