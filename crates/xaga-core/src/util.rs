use chrono::{DateTime, Days, Duration, NaiveDate, TimeZone, Utc};
use sha2::{Digest, Sha256};

/// Parses and normalises a URL: lowercases scheme + host (via the `url` crate),
/// strips the fragment, rewrites `http` to `https`, strips a leading `www.`
/// from the host (only when a dot remains, so hosts like `www.com` survive),
/// and strips any trailing slash.
///
/// The output feeds `url_hash12`, which names entry/feed/bookmark files on
/// disk. Changing these rules re-keys persisted entities and requires a data migration.
pub fn normalize_url(raw: &str) -> Result<String, url::ParseError> {
    let mut parsed = url::Url::parse(raw)?;
    parsed.set_fragment(None);
    if parsed.scheme() == "http" {
        let _ = parsed.set_scheme("https");
    }
    if let Some(stripped) = parsed
        .host_str()
        .and_then(|h| h.strip_prefix("www."))
        .filter(|h| h.contains('.'))
        .map(str::to_string)
    {
        let _ = parsed.set_host(Some(&stripped));
    }
    let mut s = parsed.to_string();
    if s.ends_with('/') {
        s.pop();
    }
    Ok(s)
}

/// Whether `raw` is an HTTP or HTTPS address. Check this before saving a new item.
/// `normalize_url` accepts other schemes so that items already saved with one can
/// still be found, moved to Trash, and deleted.
pub(crate) fn is_web_url(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

/// Returns the first 12 hex characters of the SHA-256 of `normalized`.
/// Used as a compact, filesystem-safe identifier for both feeds and documents.
pub(crate) fn url_hash12(normalized: &str) -> String {
    let hash = Sha256::digest(normalized.as_bytes());
    hex::encode(hash)[..12].to_string()
}

/// Returns the stable `id` for a feed entry.
/// Uses the Atom `<entry><id>` value when non-empty; falls back to
/// `url_hash12(normalize_url(link_href))` when the entry id is absent or blank
/// (malformed Atom).
pub(crate) fn feed_entry_id(atom_id: &str, link_href: &str) -> String {
    if !atom_id.is_empty() {
        return atom_id.to_string();
    }
    normalize_url(link_href)
        .map(|n| url_hash12(&n))
        .unwrap_or_else(|_| url_hash12(link_href))
}

/// Returns the filename lookup index. Persisted identity must be validated separately.
pub(crate) fn entity_id(path: &std::path::Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_and_https_addresses_are_web_urls() {
        for url in [
            "https://example.com/a",
            "HTTP://example.com",
            " https://x.test ",
        ] {
            assert!(is_web_url(url), "{url}");
        }
        for url in [
            "javascript:alert(1)",
            "file:///etc/hosts",
            "data:text/html,hello",
            "ftp://example.com/a",
            "mailto:a@example.com",
            "example.com/a",
            "",
        ] {
            assert!(!is_web_url(url), "{url}");
        }
    }

    #[test]
    fn normalize_url_strips_fragment() {
        assert_eq!(
            normalize_url("https://example.com/a#section").unwrap(),
            "https://example.com/a"
        );
    }

    #[test]
    fn normalize_url_rewrites_http_to_https() {
        assert_eq!(
            normalize_url("http://example.com/a").unwrap(),
            "https://example.com/a"
        );
    }

    #[test]
    fn normalize_url_strips_leading_www() {
        assert_eq!(
            normalize_url("https://www.example.com/a").unwrap(),
            "https://example.com/a"
        );
    }

    #[test]
    fn normalize_url_keeps_bare_www_host() {
        assert_eq!(
            normalize_url("https://www.com/a").unwrap(),
            "https://www.com/a"
        );
    }

    #[test]
    fn normalize_url_strips_trailing_slash() {
        assert_eq!(
            normalize_url("https://example.com/").unwrap(),
            "https://example.com"
        );
    }

    #[test]
    fn normalize_url_preserves_query() {
        assert_eq!(
            normalize_url("https://example.com/a?page=2#x").unwrap(),
            "https://example.com/a?page=2"
        );
    }

    #[test]
    fn normalize_url_combined() {
        assert_eq!(
            normalize_url("HTTP://WWW.Example.COM/a/#sec").unwrap(),
            "https://example.com/a"
        );
    }
}

pub(crate) fn local_day_start(date: NaiveDate, zone: &impl TimeZone) -> Option<DateTime<Utc>> {
    let midnight = date.and_hms_opt(0, 0, 0)?;
    // Some time zones advance their clocks at midnight.
    for hour in 0..24 {
        let start = midnight + Duration::hours(hour);
        if zone.from_local_datetime(&start).earliest().is_some() {
            for minute in ((hour - 1).max(0) * 60)..=(hour * 60) {
                let instant = midnight + Duration::minutes(minute);
                if let Some(instant) = zone.from_local_datetime(&instant).earliest() {
                    return Some(instant.with_timezone(&Utc));
                }
            }
        }
    }
    // A skipped calendar day has the same boundary as the following day.
    let next = date.checked_add_days(Days::new(1))?;
    zone.from_local_datetime(&next.and_hms_opt(0, 0, 0)?)
        .earliest()
        .map(|date| date.with_timezone(&Utc))
}
