// Generated from Rust by `npm run types:generate`. Do not edit.

export type ArticleView = "summary" | "reader";

export type Reference = { "__kind": "entry", id: string, } | { "__kind": "annotation", id: string, 
/**
 * Containing article, when known, so the annotation can be located.
 */
articleId?: string, } | { "__kind": "note", id: string, };

export type Kind = "entry" | "annotation" | "topic" | "feed" | "note";

export type Feed = { id: string, articleView: ArticleView | null, url: string, title: string, createdAt: string, updatedAt: string | null, summary: string | null, isFavorite: boolean, entryCount: number, unreadCount: number, savedCount: number, 
/**
 * The index could not be read, so the unread and Saved counts are unknown.
 */
countPending?: boolean, 
/**
 * The feed's entries, as references (`ManagedCollection<Entry>` membership).
 */
members: Array<Reference>, };

export type Topic = { id: string, title: string, createdAt: string, updatedAt: string | null, summary: string | null, threshold: number | null, isFavorite: boolean, entryCount: number, unreadCount: number, savedCount: number, 
/**
 * The index could not be read, so every count is unknown.
 */
countPending?: boolean, 
/**
 * Curated members (`ManagedCollection<Entry | Annotation | Note>` membership).
 */
members: Array<Reference>, };

export type Entry = { isSaved: boolean, tags?: Array<string>, tagIds?: Array<string>, 
/**
 * The original binary resource: absent when unknown, null when there is none. For an
 * annotation row, the parent article ID.
 */
reference?: string | null, id: string, url: string, title: string, createdAt: string, publishedAt: string | null, updatedAt: string | null, summary: string | null, isUnread: boolean, isTrashed: boolean, isFavorite: boolean, color: string | null, 
/**
 * The date chosen by `effective_at`.
 */
effectiveAt: string | null, };

export type Annotation = { tagIds?: Array<string>, 
/**
 * Readable source labels.
 */
tags?: Array<string>, id: string, 
/**
 * `title` (from `Entity`) is the highlighted text; carried so it lists in mixed collections.
 */
title: string, 
/**
 * The parent article id.
 */
reference: string, 
/**
 * One text segment per block-level element covered by the selection.
 */
text: Array<string>, 
/**
 * 0-based occurrence index for each corresponding entry in `text`.
 */
occurrence: Array<number>, color: string, 
/**
 * The user's comment on the highlight.
 */
comment: string | null, createdAt: string, };

export type SavedAnnotation = { isSaved: boolean, tagIds?: Array<string>, 
/**
 * Readable source labels.
 */
tags?: Array<string>, id: string, 
/**
 * `title` (from `Entity`) is the highlighted text; carried so it lists in mixed collections.
 */
title: string, 
/**
 * The parent article id.
 */
reference: string, 
/**
 * One text segment per block-level element covered by the selection.
 */
text: Array<string>, 
/**
 * 0-based occurrence index for each corresponding entry in `text`.
 */
occurrence: Array<number>, color: string, 
/**
 * The user's comment on the highlight.
 */
comment: string | null, createdAt: string, };

export type Article = { comment: string | null, content: string, annotations: Array<SavedAnnotation>, favicon: string | null, isSaved: boolean, tags?: Array<string>, tagIds?: Array<string>, 
/**
 * The original binary resource: absent when unknown, null when there is none. For an
 * annotation row, the parent article ID.
 */
reference?: string | null, id: string, url: string, title: string, createdAt: string, publishedAt: string | null, updatedAt: string | null, summary: string | null, isUnread: boolean, isTrashed: boolean, isFavorite: boolean, color: string | null, 
/**
 * The date chosen by `effective_at`.
 */
effectiveAt: string | null, };

export type ListEntity = { isSaved: boolean, tagIds: Array<string>, id: string, title: string, createdAt: string, url: string, isUnread: boolean, isFavorite: boolean, 
/**
 * The parent article ID. Only an annotation has one.
 */
reference?: string, color: string | null, effectiveAt: string | null, };

export type AnnotationReplacement = { oldId: string, entity: ListEntity, };

export type SiteSummary = { hostname: string, 
/**
 * @minimum 0
 * @format int
 */
entryCount: number, 
/**
 * @minimum 0
 * @format int
 */
unreadCount: number, 
/**
 * @minimum 0
 * @format int
 */
savedCount: number, };

export type EmbeddedTopic = { kind: Kind, similarity: number, id: string, title: string, createdAt: string, updatedAt: string | null, summary: string | null, threshold: number | null, isFavorite: boolean, entryCount: number, unreadCount: number, savedCount: number, 
/**
 * The index could not be read, so every count is unknown.
 */
countPending?: boolean, 
/**
 * Curated members (`ManagedCollection<Entry | Annotation | Note>` membership).
 */
members: Array<Reference>, };

export type EmbeddedFeed = { kind: Kind, similarity: number, id: string, articleView: ArticleView | null, url: string, title: string, createdAt: string, updatedAt: string | null, summary: string | null, isFavorite: boolean, entryCount: number, unreadCount: number, savedCount: number, 
/**
 * The index could not be read, so the unread and Saved counts are unknown.
 */
countPending?: boolean, 
/**
 * The feed's entries, as references (`ManagedCollection<Entry>` membership).
 */
members: Array<Reference>, };

export type EmbeddedEntry = { kind: Kind, similarity: number, isSaved: boolean, tags?: Array<string>, tagIds?: Array<string>, 
/**
 * The original binary resource: absent when unknown, null when there is none. For an
 * annotation row, the parent article ID.
 */
reference?: string | null, id: string, url: string, title: string, createdAt: string, publishedAt: string | null, updatedAt: string | null, summary: string | null, isUnread: boolean, isTrashed: boolean, isFavorite: boolean, color: string | null, 
/**
 * The date chosen by `effective_at`.
 */
effectiveAt: string | null, };

export type SimilarTopic = { id: string, title: string, };

export type AllEntitiesCounts = { 
/**
 * @minimum 0
 * @format int
 */
entryCount: number, 
/**
 * @minimum 0
 * @format int
 */
unreadCount: number, 
/**
 * @minimum 0
 * @format int
 */
savedCount: number, };

export type TagCounts = { id: string, 
/**
 * @minimum 0
 * @format int
 */
entryCount: number, 
/**
 * @minimum 0
 * @format int
 */
unreadCount: number, 
/**
 * @minimum 0
 * @format int
 */
savedCount: number, };

export type FolderCounts = { id: string, 
/**
 * @minimum 0
 * @format int
 */
entryCount: number, 
/**
 * @minimum 0
 * @format int
 */
unreadCount: number, 
/**
 * @minimum 0
 * @format int
 */
savedCount: number, };

export type CollectionMatches = { id: string, count: number, };

export type LibraryMatches = { 
/**
 * The ID of every matching item, whatever its read or Saved state.
 */
ids: Array<string>, all: number, feeds: Array<CollectionMatches>, sites: Array<CollectionMatches>, topics: Array<CollectionMatches>, tags: Array<CollectionMatches>, smartFolders: Array<CollectionMatches>, 
/**
 * The folders in Favorites. Each counts an item once.
 */
folders: Array<CollectionMatches>, 
/**
 * In the order of the requested periods.
 */
history: Array<number>, };

export type FavoriteTarget = { "type": "entry", id: string, } | { "type": "feed", id: string, } | { "type": "topic", id: string, } | { "type": "site", hostname: string, } | { "type": "smart-folder", id: string, } | { "type": "tag", id: string, } | { "type": "history", id: string, };

export type FavoriteNode = { "type": "group", id: string, title: string, children: Array<FavoriteNode>, } | FavoriteTarget;

export type Favorites = { favorites: Array<FavoriteNode>, };

export type FavoriteStatusChange = { target: FavoriteTarget, favorited: boolean, };

export type FavoriteNodeRef = { "type": "group", id: string, } | FavoriteTarget;

export type FavoriteEdit = { "action": "createGroup", id: string, title: string, parent: string | null, } | { "action": "renameGroup", id: string, title: string, } | { "action": "deleteGroup", id: string, } | { "action": "move", node: FavoriteNodeRef, parent: string | null, };

export type SmartFolder = { id: string, name: string, criteria: { topicIds: Array<string>, tagIds: Array<string>, 
/**
 * Whether a member must be in every selected Topic or in at least one. Missing
 * in folders saved before 0.30, where it reads as every Topic.
 */
topicMatch: "all" | "any", 
/**
 * Whether a member must have every selected Tag or at least one.
 */
tagMatch: "all" | "any", readStatus: "read" | "unread" | null, colors: Array<string>, }, };

export type SmartFolderEvaluation = { 
/**
 * @minimum 0
 * @format int
 */
entryCount: number, 
/**
 * @minimum 0
 * @format int
 */
unreadCount: number, 
/**
 * @minimum 0
 * @format int
 */
savedCount: number, entities: Array<ListEntity>, topicNames: Record<string, string>, tagNames: Record<string, string>, };

export type HistoryDestination = { entryId: string | null, annotationId: string | null, openingFeedId: string | null, 
/**
 * The open Collection.
 */
collectionId: string | null, 
/**
 * Qualifies `collection_id`, or `entry_id` without one: the one in Favorites.
 */
isFavorite: boolean | null, 
/**
 * Several Tags browsed together.
 */
tagIds: Array<string> | null, 
/**
 * Absent in records saved before 0.31; readers use the current default.
 */
articleView: ArticleView | null, openedFromHistory: boolean, };

export type SavedHistoryDestination = { 
/**
 * @minimum 1
 * @format int
 */
index: number, route: HistoryDestination, url: string | null, };

export type NavigationPosition = { 
/**
 * @minimum 0
 * @format int
 */
current: number, 
/**
 * @minimum 0
 * @format int
 */
last: number, };

export type NavigationResult = { 
/**
 * The visit this edit recorded.
 */
visitedAt: string | null, 
/**
 * @minimum 0
 * @format int
 */
current: number, 
/**
 * @minimum 0
 * @format int
 */
last: number, };

export type VisitedEntry = { entry: Entry, visitedAt: string, 
/**
 * `None`: the visit has no recorded view, so the article opens in its default.
 */
articleView: ArticleView | null, };

export type ImportedEntry = { entry: Entry, importedAt: string, };

export type EmbeddingStartupState = "loading" | "awaiting_library_choice" | "missing" | "disabled" | "downloading" | "validating" | "installing" | "download_failed" | "download_busy" | "initializing" | "invalid_removed" | "invalid_busy" | "invalid_retained" | "invalid_replaced" | "available" | "unavailable";

export type EmbeddingStartupStatus = { state: "loading" | "awaiting_library_choice" | "missing" | "disabled" | "downloading" | "validating" | "installing" | "download_failed" | "download_busy" | "initializing" | "invalid_removed" | "invalid_busy" | "invalid_retained" | "invalid_replaced" | "available" | "unavailable", filename: string | null, bytesReceived: number, totalBytes: number | null, error: string | null, diagnosticId: string | null, };

export type LibraryReadOnlyCause = "older" | "newer" | "unversioned" | "pending_upgrade" | "pending_other_version" | "invalid_metadata" | "lock_unavailable";

export type LibraryStatus = { path: string, appVersion: string, storedVersion: string | null, pendingTarget: string | null, readOnlyCause: LibraryReadOnlyCause | null, metadataError: string | null, openBlocked: boolean, };

export type CopiedLibraryContents = "library" | "unsupported_library" | "empty" | "other";

export type CopiedLibrary = { 
/**
 * The name of its folder.
 */
name: string, isOpen: boolean, contents: CopiedLibraryContents, };

export type UpgradePhase = "backing_up" | "preparing" | "converting" | "finishing";

export type UpgradeProgress = { phase: "backing_up" | "preparing" | "converting" | "finishing", converted: number, unchanged: number, reconciled: number, };

export type UpgradeReport = { converted: number, unchanged: number, reconciled: number, 
/**
 * Article files left as they were because of a conflicting `comment` in them,
 * relative to the library. They do not hold up the upgrade.
 */
skipped: Array<string>, errors: Array<string>, };

export type LibraryUpgrade = { "state": "idle" } | { "state": "running", progress: UpgradeProgress | null, } | { "state": "failed", message: string, errors: Array<string>, readError: string | null, } | { "state": "succeeded", report: UpgradeReport, restarting: boolean, readError: string | null, };

export type MissingPart = "nothing" | "rows" | "vectors";

export type IndexStatus = { "state": "off" } | { "state": "preparing" } | { "state": "not_built" } | { "state": "ready", missing: MissingPart, } | { "state": "failed" };

export type RebuildState = { "state": "idle" } | { "state": "preparing" } | { "state": "rows", done: number, total: number, } | { "state": "vectors", done: number, total: number, } | { "state": "failed" };

export type RebuildEstimate = { 
/**
 * Articles, Topics, and Feeds, including articles in Trash.
 */
records: number, rowSeconds: number, vectorSeconds: number, };

export type Tag = { 
/**
 * @format uuid-v4
 */
id: string, 
/**
 * @minLength 1
 */
name: string, };

export type TagMerge = { 
/**
 * @format uuid-v4
 */
sourceId: string, 
/**
 * @format uuid-v4
 */
destinationId: string, 
/**
 * @format uuid-v4
 */
survivorId: string, destinationName: string, };

export type TagSnapshot = { tags: Array<Tag>, 
/**
 * @elementFormat uuid-v4
 */
renaming: Array<string>, 
/**
 * @elementFormat uuid-v4
 */
deleting: Array<string>, merging: Array<TagMerge>, };

export type EntryTagChange = { entryId: string, 
/**
 * @format uuid-v4
 */
tagId: string, assigned: boolean, };

export type AnnotationTagChange = { entryId: string, annotationId: string, 
/**
 * @format uuid-v4
 */
tagId: string, assigned: boolean, };

export type SerializedError = { diagnosticId?: string, code: ErrorCode, message: string, detail: string, };

export type ArticleDiagnosticOutcome = "started" | "succeeded" | "failed" | "warning" | "skipped" | "cancelled";

export type DownloadDiagnostic = { loaderLabel: string, sourceUrl: string, currentUrl: string | null, downloadUrl: string, destination: string | null, success: boolean | null, };

export type ArticleDiagnostic = { id: string, startedAtMs: number, mode: string, outcome: ArticleDiagnosticOutcome | null, events: Array<{ elapsedMs: number, source: string, step: string, outcome: ArticleDiagnosticOutcome, code: string, detail: string, download?: DownloadDiagnostic, }>, droppedEvents: number, };

export type ErrorConsoleSnapshot = { groups: Array<{ id: string, count: number, firstAt: number, lastAt: number, truncated: boolean, code: string, operation: string | null, target: string | null, message: string, severity: "error" | "warning", detail: string, diagnosticId: string | null, feedFailure: { id: string, title: string, code: string, message: string, } | null, }>, selectedId: string | null, revision: number, };

export type ProcessorCapture = { useDeclaredFavicon: boolean, url: string, html: string, 
/**
 * `data:` URIs by address, for the images the page had downloaded.
 */
images: Record<string, string>, };

export type FeedHtml = { 
/**
 * Titles, the Feed's name and author names, which keep no tags.
 */
text: Array<string>, 
/**
 * Summaries, article content and the Feed's description.
 */
html: Array<string>, };

export type ProcessorInput = { "kind": "article" } & ProcessorCapture | { "kind": "feed" } & FeedHtml;

export type ProcessedArticle = { title: string, markdown: string, favicon: string | null, imageData: Record<string, string>, };

export type LoadArticleResult = { mimeType: string, article: ProcessedArticle | null, 
/**
 * Addresses of the page's icons, best first, for the command that saves the article.
 */
faviconCandidates: Array<string>, 
/**
 * Base64-encoded validated PDF bytes for inline viewing.
 */
pdfBase64: string | null, pdfEntryId?: string, };

export type LoaderPageLoaded = { url: string, };

export type LoaderClosed = { 
/**
 * The URL the loader window was opened with (the main window's request).
 */
loaderUrl: string, 
/**
 * The URL the page was actually on when the window closed (redirects,
 * SPA canonicalization, or user navigation may have moved it).
 */
pageUrl: string, 
/**
 * Whether `pageUrl` still denotes the same page as `loaderUrl` under
 * `normalize_url`. A mismatch cannot provide a replacement article.
 */
samePage: boolean, captureId: string | null, processing: boolean, article: ProcessedArticle | null, error: SerializedError | null, };

export type CollectionFilter = "unread" | "saved" | "all";

export type BookmarkResult = { entry: Entry, indexUpdated: boolean, };

export type EntryFailure = { id: string, error: SerializedError, };

export type AddFeedError = { savedFeedId?: string, diagnosticId?: string, code: ErrorCode, message: string, detail: string, };

export type AddedFeed = { feed: Feed, entries?: Array<Entry>, };

export type FeedRefreshFailure = { id: string, title: string, code: ErrorCode, message: string, };

export type FeedRefreshOutcome = { feeds: Array<Feed>, failures: Array<FeedRefreshFailure>, };

export type FetchSettings = { refererAllowed: boolean, gzipAllowed: boolean, httpAllowed: boolean, connectNonstandardPortsAllowed: boolean, maxRedirects: string, loaderTimeoutSecs: string, feedTimeoutSecs: string, feedMaxBodyBytes: string, easyPrivacyRefreshDays: string, };

export type HtmlReaderPrefs = { fontFamily: string, fontSize: number, lineHeight: number, };

export type FeedImportResult = { added: Array<Feed>, skipped: Array<string>, failed: number, };

export type BookmarkImportResult = { added: Array<string>, updated: Array<string>, failed: number, };

export type ErrorCode = "annotation:not-found" | "app:error" | "app:unavailable-on-ios" | "article:indexed-db-policy" | "article:processing" | "article:too-many-redirects" | "article:unsupported-download" | "bookmark:export-incomplete" | "bookmark:invalid-url" | "bookmark:io" | "bookmark:no-saved-articles" | "bookmark:no-tagged-articles" | "command:unauthorized" | "embeddings:arrow" | "embeddings:io" | "embeddings:json" | "embeddings:lancedb" | "embeddings:model" | "embeddings:model-download" | "embeddings:parse" | "embeddings:tokenize" | "entity:io" | "entry:color-change-requires-replace" | "entry:external-edit" | "entry:in-trash" | "entry:invalid-color" | "entry:invalid-id" | "entry:invalid-url" | "entry:io" | "entry:malformed" | "entry:not-found" | "entry:restore-conflict" | "entry:too-large" | "favorites:destination-unavailable" | "favorites:duplicate-group-path" | "favorites:invalid-store" | "feed:atom-parse" | "feed:body-too-large" | "feed:http" | "feed:http-blocked" | "feed:invalid-url" | "feed:io" | "feed:missing-self-link" | "feed:not-found" | "feed:parse" | "feed:saved-refresh" | "feed:writer" | "import:too-large" | "index:busy" | "index:incomplete" | "index:model-unavailable" | "index:not-built" | "index:not-deleted" | "index:not-rebuilt" | "index:preparing" | "index:unavailable" | "library:busy" | "library:indexing-disabled" | "library:read-only" | "library:unsupported" | "proxy:bad-request" | "proxy:blocked" | "proxy:dns" | "settings:busy" | "settings:invalid-fetch-setting" | "settings:invalid-import-limit" | "settings:stale-view" | "smart-folder:impact-changed" | "smart-folder:invalid" | "smart-folder:missing-criteria" | "smart-folder:not-found" | "smart-folder:unavailable" | "tags:busy" | "tags:collision" | "tags:deleting" | "tags:impact-changed" | "tags:invalid-name" | "tags:invalid-store" | "tags:stale" | "topic:external-edit" | "topic:io" | "topic:malformed" | "topic:not-found" | "topic:too-large" | "website-data:remains" | "writer:closed" | "writer:library-format" | "writer:ownership-lost" | "writer:shutting-down";

export type FeedImportOutcome = { result: FeedImportResult | null, error: SerializedError | null, };

export type BookmarkImportOutcome = { result: BookmarkImportResult | null, error: SerializedError | null, };

export type ExportOutcome = { result: null, error: SerializedError | null, };
