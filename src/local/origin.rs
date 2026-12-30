//! Who is answered: the checkout's code is served without a password, so only programs of this computer.

use url::Url;

const HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// Whether a program of this computer asks, and not a site open in its browser.
pub fn is_local(host: Option<&str>, origin: Option<&str>) -> bool {
    let Ok(asked) = Url::parse(&format!("http://{}", host.unwrap_or_default())) else {
        return false;
    };

    let place = |url: &Url| (url.host_str().map(ToOwned::to_owned), url.port());

    // A site can point its own name at this computer: then the host is that name.
    asked.host_str().is_some_and(|name| HOSTS.contains(&name))
        && origin.is_none_or(|origin| Url::parse(origin).is_ok_and(|origin| place(&origin) == place(&asked)))
}

#[cfg(test)]
mod tests {
    use super::is_local;

    #[test]
    fn answers_this_computers_page_and_programs_not_other_sites() {
        let port = Some("localhost:4477");
        assert!(is_local(port, None));
        assert!(is_local(Some("127.0.0.1:4477"), Some("http://127.0.0.1:4477")));
        assert!(!is_local(port, Some("https://example.com")));
        assert!(!is_local(port, Some("http://localhost:3000")));
        assert!(!is_local(port, Some("null")));
        assert!(!is_local(Some("example.com:4477"), Some("http://example.com:4477")));
        assert!(!is_local(Some("localhost.example.com"), None));
        assert!(!is_local(None, None));
    }
}
