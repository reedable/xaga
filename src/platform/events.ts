// The event names the rust layer raises:
//   DOMAIN_EVENT ↔ DomainEvent  (crates/xaga-core/src/events.rs)
//   APP_EVENT    ↔ AppEvent     (src-tauri/src/events.rs)
// Hand-maintained against the rust enums. The rust `name()` tests pin each
// list and this file pins the same set, so a name added on one side without
// the other fails a test rather than becoming an event nobody listens for.

export const DOMAIN_EVENT = [
  "tags:changed", // payload: TagSnapshot; committed definitions and transition status
  "annotation-tags:changed", // payload: AnnotationTagChange
  "entry-tags:changed", // payload: EntryTagChange; committed assignment delta
  "tag:created", // payload: Tag; emitted only for a newly committed definition
  "unread:changed", // payload: Entry[] (schema-minted)
  "pins:organized", // payload: PinEdit; committed organization change
  "smart-folders:changed", // payload: none; a definition was saved or removed
  "pin:changed", // payload: { target: PinTarget, pinned: boolean }
  "entry-pin:changed", // payload: Entry
  "bookmark:changed", // payload: Entry (schema-minted)
  "annotation:changed", // payload: ListEntity (schema-minted)
  "annotation:replaced", // payload: { oldId, entity: ListEntity }
  "annotation:removed", // payload: string (annotation id)
  "favicon:changed", // payload: Article (schema-minted)
  "embedding:startup-changed", // payload: EmbeddingStartupStatus
  "embedding:changed", // payload: none
  "embedding:shutdown", // payload: none
  "feed:refreshed", // payload: Feed (schema-minted)
  "feeds:refreshed", // payload: none
  "library:mode-changed", // payload: boolean (isLibraryReadOnly)
] as const;
export type DomainEvent = (typeof DOMAIN_EVENT)[number];

export const APP_EVENT = [
  "error-console:changed",
  "app:error", // payload: AppError (optional diagnosticId)
  "settings:theme", // payload: string
  "settings:xaga-colors", // payload: boolean
  "history:enabled", // payload: boolean
  "history:cleared", // payload: none
  "settings:refresh-on-startup", // payload: boolean
  "settings:html-reader-font-family", // payload: string
  "settings:html-reader-font-size", // payload: number
  "settings:html-reader-line-height", // payload: number
  "settings:html-reader-view", // payload: string
  "settings:inline-pdf-reader", // payload: boolean
  "settings:allowed-domains", // payload: string[]
  "menu:open-library", // payload: none
  "menu:set-theme", // payload: string
  "menu:show-sidebar", // payload: boolean
  "menu:collection-filter", // payload: CollectionFilter
  "menu:html-reader-view", // payload: string
  "menu:clear-history", // payload: none
  "menu:find", // payload: none
  "menu:history-navigate", // payload: "back" | "forward"
  "menu:shortcut", // payload: string (projection-specific item key; "all" for All Items)
  "feeds:imported", // payload: ImportOutcome<Feed>
  "feeds:exported", // payload: ExportOutcome
  "bookmarks:imported", // payload: BookmarkImportOutcome
  "bookmarks:exported", // payload: ExportOutcome
  "loader:will-unload", // payload: string (url)
  "loader:page-loaded", // payload: { url }
  "loader:closed", // payload: LoaderClosed
] as const;
export type AppEvent = (typeof APP_EVENT)[number];
