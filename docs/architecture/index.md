# Architecture

## Library

- [Library directory layout](library/library_layout.md)
- [Library version metadata](library/library_version.md)
- [Organization Model](library/organization_model.md)
- [Persisted entity identity](library/persisted_entity_identity.md)
- [Library favorites store](library/favorites.md)
- [Sites](library/sites.md)
- [Tag storage](library/tags.md)

## Runtime

- [Article loading diagnostics](runtime/article_loading_diagnostics.md)
- [Xaga commands and queued jobs](runtime/carry_intent_end_to_end.md)
- [Crash consistency](runtime/crash_consistency.md)
- [Definition of Priority](runtime/definition_of_priority.md)
- [Design Scale](runtime/design_scale.md)
- [Entry timestamps](runtime/entry_timestamps.md)
- [Feed refresh](runtime/feed_refresh.md)
- [Index access](runtime/index_access.md)
- [Layer Ownership](runtime/layer_ownership.md)
- [Single-writer account lock](runtime/single_writer_account_lock.md)
- [Single-writer library lock](runtime/single_writer_library_lock.md)

## Interface

- [App layout](interface/app_layout.md)
- [Inspector](interface/article_inspector.md)
- [Error Console](interface/error_console.md)
- [ListView behavior](interface/list_view.md)
- [Type identity](interface/type_identity.md)

## Security

- [Tauri command surface](security/command_surface.md)
- [Embedding model content trust](security/embedding_model_trust.md)
- [Fetching untrusted remote content](security/fetching_remote_content.md)
- [Handling persisted content: reading storage back as untrusted input](security/handling_persisted_content.md)
- [Handling untrusted remote content: parsing, processing, ingest persistence](security/handling_remote_content.md)
- [Handling user-supplied content: OPML and bookmarks.html import](security/handling_user_supplied_content.md)
- [LanceDB filters: no query text from values](security/index_filters.md)
- [Network resource lifetime and privacy](security/performance_tradeoff.md)
- [Wry download response routing](security/wry_pdf_routing.md)
