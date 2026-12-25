//! The core error umbrella raised to the command layer.
//!
//! `DomainError` aggregates the per-subsystem error enums — it does *not*
//! replace them. Each subsystem still owns its own enum next to its meaning
//! (`EntryError`, `FeedError`, …, honoring the anti-central-collection
//! convention in `consts.rs`); this type is the single value the command layer
//! (`src-tauri`) converts into an `AppError` for the webview. It is the error
//! sibling of `crate::events::DomainEvent`: one typed value per layer, each
//! variant owning a stable string `code()` the UI matches on.
//!
//! Two audiences per error:
//! - **`code()`** — a stable, colon/kebab identifier the UI switches on,
//!   generated into `src/platform/generated/names.ts`.
//! - **`user_message()`** — a generic, safe sentence with no file fragments,
//!   ids, or URLs. The full technical text stays in `Display`, which the
//!   command layer logs as the error's `detail`.
//!
//! Wrapper variants delegate downward: a `Writer(WriterError::Entry(..))`
//! surfaces the inner `entry:*` code, not a generic writer code — the UI sees
//! what actually failed.

use thiserror::Error;

use crate::embeddings::EmbeddingsError;
use crate::library_writer::WriterError;
use crate::network_proxy::ProxyError;
use crate::persistence::bookmarks::BookmarksError;
use crate::persistence::entries::EntryError;
use crate::persistence::feeds::FeedError;
use crate::persistence::topics::TopicsError;
use crate::query::entities::EntityError;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error(transparent)]
    Tags(#[from] crate::tags::TagsError),
    #[error(transparent)]
    SmartFolders(#[from] crate::smart_folders::SmartFolderError),
    #[error(transparent)]
    Favorites(#[from] crate::favorites::FavoritesError),
    #[error(transparent)]
    Entry(#[from] EntryError),
    #[error(transparent)]
    Feed(#[from] FeedError),
    #[error(transparent)]
    Embeddings(#[from] EmbeddingsError),
    #[error(transparent)]
    Topics(#[from] TopicsError),
    #[error(transparent)]
    Bookmarks(#[from] BookmarksError),
    #[error(transparent)]
    Entity(#[from] EntityError),
    #[error(transparent)]
    Writer(#[from] WriterError),
    #[error(transparent)]
    Proxy(#[from] ProxyError),
}

/// Defines an error enum's `code()` and `all_codes()` from one table. Variants in
/// `from` wrap another error and reuse its codes. `code()` is an exhaustive match,
/// so every code it returns is also in `all_codes()`.
#[doc(hidden)]
#[macro_export]
macro_rules! error_codes {
    ($vis:vis, from { $($inner:ident: $error:ty),+ $(,)? } $($pattern:pat => $code:literal),* $(,)?) => {
        $crate::error_codes!(@define $vis, [$($inner: $error),+] $($pattern => $code),*);
    };
    (@define $vis:vis, [$($inner:ident: $error:ty),*] $($pattern:pat => $code:literal),*) => {
        $vis fn code(&self) -> &'static str {
            match self {
                $(Self::$inner(error) => error.code(),)*
                $($pattern => $code,)*
            }
        }

        /// Every code `code()` can return, sorted.
        #[allow(dead_code)] // Read by the TypeScript generator.
        $vis fn all_codes() -> std::collections::BTreeSet<&'static str> {
            #[allow(unused_mut)]
            let mut codes = std::collections::BTreeSet::from([$($code),*]);
            $(codes.extend(<$error>::all_codes());)*
            codes
        }
    };
    ($vis:vis, $($pattern:pat => $code:literal),+ $(,)?) => {
        $crate::error_codes!(@define $vis, [] $($pattern => $code),+);
    };
}

impl DomainError {
    // The stable code the UI matches on. Delegates to the wrapped subsystem
    // error so the code names the actual failure.
    crate::error_codes! {
        pub,
        from {
            Tags: crate::tags::TagsError,
            SmartFolders: crate::smart_folders::SmartFolderError,
            Favorites: crate::favorites::FavoritesError,
            Entry: EntryError,
            Feed: FeedError,
            Embeddings: EmbeddingsError,
            Topics: TopicsError,
            Bookmarks: BookmarksError,
            Entity: EntityError,
            Writer: WriterError,
            Proxy: ProxyError,
        }
    }

    /// A user-safe message. Full detail stays in `Display`.
    pub fn user_message(&self) -> &'static str {
        match self {
            DomainError::Tags(e) => e.user_message(),
            DomainError::SmartFolders(e) => e.user_message(),
            DomainError::Favorites(e) => e.user_message(),
            DomainError::Entry(e) => e.user_message(),
            DomainError::Feed(e) => e.user_message(),
            DomainError::Embeddings(e) => e.user_message(),
            DomainError::Topics(e) => e.user_message(),
            DomainError::Bookmarks(e) => e.user_message(),
            DomainError::Entity(e) => e.user_message(),
            DomainError::Writer(e) => e.user_message(),
            DomainError::Proxy(e) => e.user_message(),
        }
    }
}

#[cfg(test)]
mod tests {
    /// Codes are namespaced with a colon.
    #[test]
    fn codes_are_wellformed() {
        for code in super::DomainError::all_codes() {
            assert!(code.contains(':'), "code {code:?} is not namespaced");
        }
    }

    /// Delegation is wired: a wrapped error surfaces the inner code, and the
    /// `#[from]` chain lands on the right umbrella variant.
    #[test]
    fn wrappers_delegate_to_inner_code() {
        use super::*;
        let entry = EntryError::NotFound;
        let via_writer: DomainError = WriterError::from(EntryError::NotFound).into();
        assert_eq!(via_writer.code(), entry.code());
        assert_eq!(via_writer.code(), "entry:not-found");
        let direct: DomainError = EntryError::InvalidId.into();
        assert_eq!(direct.code(), "entry:invalid-id");
        assert!(!direct.user_message().is_empty());
    }
}
