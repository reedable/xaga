// Core layers, kept deliberately separate:
//   domain      — the pure model, carried end-to-end as the queue payload
//   persistence — domain <-> .md/.atom/.html (produces domain objects; no dependency on `embeddings`)
//   embeddings  — domain <-> LanceDB (consumes domain objects; no .md parsing)
//   query       — read-side joins over both
//   recovery    — the filesystem-reading producer that reconciles files into the index
pub mod atom;
mod consts; // intentional empty guardrail — keep; see consts.rs
pub mod domain;
pub mod embeddings;
pub mod error;
pub mod events;
pub mod favorites;
pub mod fs;
mod html_text;
pub mod library;
pub mod library_writer;
pub(crate) mod md;
pub mod network_proxy;
pub mod persistence;
pub mod query;
pub mod recovery;
mod saved;
pub(crate) mod site;
pub mod smart_folders;
pub mod tags;
pub mod types;
pub mod util;

#[cfg(test)]
mod feed_capture_tests;
#[cfg(test)]
mod feed_text_tests;
#[cfg(test)]
mod test_log;
