//! What entities have in common. Each capability is declared once, here: the declaration
//! produces the Rust trait and, for `npm run types:generate`, the TypeScript type that
//! `src/domain.ts` builds the UI's domain types from.
//!
//! Capabilities are traits because the types that have them store their fields differently:
//! an annotation always has a color, and an article may have none.

use chrono::{DateTime, Utc};

/// Declares capability traits, and `typescript` with the matching types.
///
/// Every method becomes a key in `camelCase`, with the TypeScript form of its return type or
/// of the type after `as`. A method with a default becomes an optional key, because an entity
/// that does not report the value leaves the key out. In the UI, `null` means that there is
/// none and `undefined` that it is not known. Methods under `native` have no TypeScript form.
macro_rules! capabilities {
    ($(
        $(#[doc = $doc:literal])*
        pub trait $name:ident $(: $parent:ident)? {
            $(
                $(#[doc = $method_doc:literal])*
                fn $method:ident(&$this:ident) -> $value:ty $(as $sent:ty)? $(= $default:expr)?;
            )*
        } $(native { $($native:tt)* })?
    )*) => {
        $(
            $(#[doc = $doc])*
            pub trait $name $(: $parent)? {
                $(capabilities!(@method
                    [$(#[doc = $method_doc])*] $method $this [$value] $($default)?
                );)*
                $($($native)*)?
            }
        )*

        /// The TypeScript type of every capability.
        #[cfg(feature = "typescript")]
        pub fn typescript(config: &ts_rs::Config) -> String {
            [$(
                typescript_type(
                    &[$($doc),*],
                    stringify!($name),
                    &[$(stringify!($parent))?],
                    &[$((
                        &[$($method_doc),*],
                        stringify!($method),
                        capabilities!(@optional $($default)?),
                        capabilities!(@sent config [$value] $($sent)?),
                    )),*],
                ),
            )*]
            .concat()
        }
    };

    (@method [$($doc:tt)*] $method:ident $this:ident [$value:ty]) => {
        $($doc)*
        fn $method(&$this) -> $value;
    };
    (@method [$($doc:tt)*] $method:ident $this:ident [$value:ty] $default:expr) => {
        $($doc)*
        fn $method(&$this) -> $value {
            $default
        }
    };

    (@optional) => { false };
    (@optional $default:expr) => { true };

    (@sent $config:ident [$value:ty]) => { <$value as ts_rs::TS>::inline($config) };
    (@sent $config:ident [$value:ty] $sent:ty) => { <$sent as ts_rs::TS>::inline($config) };
}

capabilities! {
    /// Anything with an identity and a title.
    pub trait Entity {
        fn id(&self) -> &str;
        fn title(&self) -> &str;
    }

    /// An entity with an independent managed record and lifecycle.
    pub trait ManagedEntity: Entity {
        fn created_at(&self) -> &str;
        fn updated_at(&self) -> Option<&str> = None;
        /// A short description.
        fn summary(&self) -> Option<&str> = None;
        /// ISO-8601 publish date.
        fn published_at(&self) -> Option<&str> = None;
        /// The date that lists show and sort by, as of now.
        fn effective_at(&self) -> Option<DateTime<Utc>> as Option<String> =
            super::effective_at_as(self, Utc::now());
    } native {
        /// Whether this is an Entry, whose date never lies in the future.
        fn is_entry(&self) -> bool {
            false
        }
    }

    /// Has an address on the web.
    pub trait WebResource: ManagedEntity {
        fn url(&self) -> &str;
    }

    /// Can carry the user's own comment.
    pub trait Commentable: ManagedEntity {
        fn comment(&self) -> Option<&str>;
    }

    /// Has a body to read, which the user can comment on.
    pub trait Document: Commentable {
        fn content(&self) -> &str;
    }

    /// Authoritative summary counts, independent of how many members are loaded.
    pub trait Countable {
        fn entry_count(&self) -> usize;
        fn unread_count(&self) -> usize;
        fn saved_count(&self) -> usize;
        /// The index could not be read, so counts that come from it are unknown.
        fn count_pending(&self) -> bool = false;
    }

    /// Can be listed in Favorites.
    pub trait Favoritable: ManagedEntity {
        fn is_favorite(&self) -> bool;
    }

    /// Can be marked with a color: a bookmarked Entry, an Annotation, or a Note.
    pub trait Colorable: ManagedEntity {
        fn color(&self) -> Option<&str>;
    }
}

#[cfg(feature = "typescript")]
fn typescript_type(
    docs: &[&str],
    name: &str,
    parent: &[&str],
    keys: &[(&[&str], &str, bool, String)],
) -> String {
    let comment = |docs: &[&str], indent: &str| match docs {
        [] => String::new(),
        docs => {
            let text: Vec<_> = docs.iter().map(|line| line.trim()).collect();
            format!("{indent}/** {} */\n", text.join(" "))
        }
    };
    let keys: String = keys
        .iter()
        .map(|(docs, method, optional, value)| {
            let mut words = method.split('_');
            let mut key = words.next().unwrap_or_default().to_owned();
            for word in words {
                key.push_str(&word[..1].to_uppercase());
                key.push_str(&word[1..]);
            }
            let mark = if *optional { "?" } else { "" };
            format!("{}  {key}{mark}: {value};\n", comment(docs, "  "))
        })
        .collect();
    let parent: String = parent.iter().map(|parent| format!("{parent} & ")).collect();
    format!(
        "\n{}export type {name} = {parent}{{\n{keys}}};\n",
        comment(docs, "")
    )
}
