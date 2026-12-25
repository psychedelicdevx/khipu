use std::time::{SystemTime, UNIX_EPOCH};

use ureq::http::Uri;

use crate::cookie::from_http_date;

const MOST: usize = 1000;

struct Cookie {
    name: String,
    value: String,
    domain: String,
    exact: bool,
    path: String,
    secure: bool,
    expires: Option<u64>,
}

#[derive(Default)]
pub(super) struct Jar(Vec<Cookie>);

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn host(url: &Uri) -> String {
    url.host().unwrap_or_default().to_ascii_lowercase()
}

fn within(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.') && host.parse::<std::net::IpAddr>().is_err())
}

fn beneath(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || folder.ends_with('/') || rest.starts_with('/'))
}

impl Jar {
    pub(super) fn store(&mut self, url: &Uri, line: &str, now: u64) {
        let mut parts = line.split(';');
        let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
            return;
        };
        let folder = url.path().rsplit_once('/').map_or("", |(folder, _)| folder);
        let mut cookie = Cookie {
            name: name.trim().to_string(),
            value: value.trim().to_string(),
            domain: host(url),
            exact: true,
            path: if folder.is_empty() { "/" } else { folder }.to_string(),
            secure: false,
            expires: None,
        };
        let mut age = None;
        for part in parts {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "domain" if !value.is_empty() => {
                    cookie.domain = value.trim_start_matches('.').to_ascii_lowercase();
                    cookie.exact = false;
                }
                "path" if value.starts_with('/') => cookie.path = value.to_string(),
                "secure" => cookie.secure = true,
                "expires" => cookie.expires = from_http_date(value),
                "max-age" => age = value.parse::<i64>().ok(),
                _ => {}
            }
        }
        if let Some(age) = age {
            cookie.expires = Some(now.saturating_add_signed(age));
        }
        let own = host(url);
        let shared = !cookie.exact && cookie.domain != own;
        let foreign = !within(&own, &cookie.domain) || shared && !cookie.domain.contains('.');
        let unsafe_origin = cookie.secure && !safe(url);
        if cookie.name.is_empty() || foreign || unsafe_origin {
            return;
        }
        self.0.retain(|old| {
            old.expires.is_none_or(|end| end > now)
                && (&old.name, &old.domain, &old.path)
                    != (&cookie.name, &cookie.domain, &cookie.path)
        });
        if cookie.expires.is_none_or(|end| end > now) {
            if self.0.len() >= MOST {
                self.0.remove(0);
            }
            self.0.push(cookie);
        }
    }

    pub(super) fn header(&self, url: &Uri, now: u64) -> Option<String> {
        let own = host(url);
        let mut found: Vec<&Cookie> = self
            .0
            .iter()
            .filter(|cookie| {
                let there = own == cookie.domain || !cookie.exact && within(&own, &cookie.domain);
                there
                    && beneath(url.path(), &cookie.path)
                    && (!cookie.secure || safe(url))
                    && cookie.expires.is_none_or(|end| end > now)
            })
            .collect();
        found.sort_by_key(|cookie| std::cmp::Reverse(cookie.path.len()));
        let pairs: Vec<String> = found
            .iter()
            .map(|cookie| format!("{}={}", cookie.name, cookie.value))
            .collect();
        (!pairs.is_empty()).then(|| pairs.join("; "))
    }
}

fn safe(url: &Uri) -> bool {
    url.scheme_str() == Some("https") || matches!(url.host(), Some("localhost" | "127.0.0.1"))
}

#[cfg(test)]
mod tests {
    use super::Jar;

    #[test]
    fn cookies_go_only_where_they_belong() {
        let mut jar = Jar::default();
        let from = "https://api.example.com/v1/login".parse().unwrap();
        for line in [
            "a=1",
            "b=2; Path=/; Domain=example.com; Secure",
            "c=3; Path=/; Max-Age=10",
            "d=4; Path=/; Expires=Thu, 01 Jan 1970 00:00:20 GMT",
            "e=5; Domain=other.com",
            "f=6; Domain=com",
            "g=7; Path=/v",
            "=8",
            "nothing",
        ] {
            jar.store(&from, line, 5);
        }
        for (url, now, sent) in [
            ("https://api.example.com/v1/users", 6, "a=1; b=2; c=3; d=4"),
            ("https://api.example.com/v1", 6, "a=1; b=2; c=3; d=4"),
            ("https://api.example.com/v10", 6, "b=2; c=3; d=4"),
            ("https://api.example.com/v/1", 6, "g=7; b=2; c=3; d=4"),
            ("https://api.example.com/", 15, "b=2; d=4"),
            ("https://api.example.com/", 20, "b=2"),
            ("http://api.example.com/", 6, "c=3; d=4"),
            ("https://www.example.com/", 6, "b=2"),
            ("https://badexample.com/", 6, ""),
        ] {
            let header = jar.header(&url.parse().unwrap(), now);
            assert_eq!(header.unwrap_or_default(), sent, "{url} at {now}");
        }
        jar.store(
            &from,
            "b=; Path=/; Domain=example.com; Secure; Max-Age=0",
            6,
        );
        let left = jar.header(&"https://www.example.com/".parse().unwrap(), 6);
        assert_eq!(left, None);
    }
}
