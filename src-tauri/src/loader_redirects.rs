//! Limits the redirects a loader window follows before its first page starts
//! loading. See docs/architecture/security/fetching_remote_content.md.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Error returned by a load that ended at the cap.
pub(crate) const TOO_MANY_REDIRECTS: &str = "the page redirected too many times";
/// Diagnostic code for the same condition, equal to the command's error code.
pub(crate) const TOO_MANY_REDIRECTS_CODE: &str = "article:too-many-redirects";

/// WebKit asks for permission once for the initial request and once for each
/// main-frame redirect, so a count identifies redirects until a page starts
/// loading. After that, iframes and scripts use the same callback.
pub(crate) struct RedirectCap {
    max_redirects: u32,
    navigations: AtomicU32,
    page_started: AtomicBool,
    refused: tokio::sync::Notify,
}

impl RedirectCap {
    pub(crate) fn new(max_redirects: u32) -> Self {
        Self {
            max_redirects,
            navigations: AtomicU32::new(0),
            page_started: AtomicBool::new(false),
            refused: tokio::sync::Notify::new(),
        }
    }

    /// Returns false for the redirect over the cap, before its request is sent.
    pub(crate) fn allows_navigation(&self) -> bool {
        if self.page_started.load(Ordering::SeqCst) {
            return true;
        }
        let redirects = self.navigations.fetch_add(1, Ordering::SeqCst);
        if redirects <= self.max_redirects {
            return true;
        }
        self.refused.notify_one();
        false
    }

    pub(crate) fn stop_counting(&self) {
        self.page_started.store(true, Ordering::SeqCst);
    }

    /// Resolves once a redirect has been refused, including one refused earlier.
    pub(crate) async fn refused(&self) {
        self.refused.notified().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn refuses_the_redirect_over_the_cap() {
        for max_redirects in [0, 2] {
            let cap = RedirectCap::new(max_redirects);
            assert!(cap.allows_navigation(), "initial request");
            for _ in 0..max_redirects {
                assert!(cap.allows_navigation());
            }
            assert!(!cap.allows_navigation());
            // The refusal can precede the wait for it.
            tokio::time::timeout(std::time::Duration::from_secs(1), cap.refused())
                .await
                .unwrap();
        }
    }

    #[test]
    fn allows_every_navigation_after_the_page_starts() {
        let cap = RedirectCap::new(0);
        assert!(cap.allows_navigation());
        cap.stop_counting();
        for _ in 0..3 {
            assert!(cap.allows_navigation());
        }
    }
}
