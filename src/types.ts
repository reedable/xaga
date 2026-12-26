import type { HistoryPeriod } from "./readingHistory";
// Derived types. The domain model lives in ./domain; this module re-exports it and adds the
// cache/query (derived) and UI/navigation shapes built on top of it.

export * from "./domain";

import type { AppError } from "./platform/errors";
import {
  isManagedEntity,
  type Entry,
  type Annotation,
  type Topic,
  type Feed,
  type Site,
  type ManagedEntity,
  type Countable,
} from "./domain";

// ── Utils ────────────────────────────────────────────────────────────────────

export type AbortError = DOMException;

export function isAbortError(value?: unknown): value is AbortError {
  return value instanceof DOMException && value?.name === "AbortError";
}

// ── Query results (derived) ────────────────────────────────────────────────────

/** A managed entity carrying its similarity score from an embedding query. */
export type Ranked<T extends ManagedEntity> = T & { similarity: number };

export type RankedEntity = Ranked<Entry> | Ranked<Topic> | Ranked<Feed>;

export function isRanked<T extends ManagedEntity>(
  o: T | null | undefined
): o is Ranked<T> {
  return !!o && typeof (o as Ranked<T>).similarity === "number";
}

// ── Entities list (derived) ────────────────────────────────────────────────────────

/** An entity in the list returned by listAllEntities: an entry (any state) or an annotation. */
export type ListEntity = Entry | PartialAnnotation;

export type AllEntitiesCounts = {
  entryCount: number;
  unreadCount: number;
  savedCount: number;
};

// ── Cache projection (derived) ──────────────────────────────────────────────────

/** An annotation record as stored in the embeddings DB — no text[]/occurrence[]/content. */
export type PartialAnnotation = Pick<
  Annotation,
  | "__kind"
  | "id"
  | "title"
  | "createdAt"
  | "reference"
  | "color"
  | "tagIds"
  | "isSaved"
> & { url: string };

/** A list Annotation has the annotation brand and its parent's URL. */
export function isPartialAnnotation(
  entity?: unknown
): entity is PartialAnnotation {
  return (
    isManagedEntity(entity) &&
    "__kind" in entity &&
    entity.__kind === "annotation" &&
    "reference" in entity &&
    typeof entity.reference === "string" &&
    "color" in entity &&
    typeof entity.color === "string" &&
    "url" in entity &&
    typeof entity.url === "string"
  );
}

// ── Presentation ──────────────────────────────────────────────────────────────

const FILTERS = [
  "recommended",
  "all",
  "unread",
  "bookmarked",
  "saved",
  "archived",
] as const;

export type Filter = (typeof FILTERS)[number];

export function isFilter(value?: unknown): value is Filter {
  return (
    !!value &&
    typeof value === "string" &&
    (FILTERS as readonly string[]).includes(value)
  );
}

const TOPIC_SORTS = ["similarity", "timestamp"] as const;

export type TopicSort = (typeof TOPIC_SORTS)[number];

export function isTopicSort(value?: unknown): value is TopicSort {
  return TOPIC_SORTS.some((sort) => sort === value);
}

const HTML_READER_VIEWS: string[] = ["reader", "summary"] as const;

export type HtmlReaderView = (typeof HTML_READER_VIEWS)[number];

export function isHtmlReaderView(
  value?: string | null
): value is HtmlReaderView {
  return !!value && HTML_READER_VIEWS.includes(value);
}

/** A saved filter view: a count-bearing managed entity that carries a Filter (e.g. Unread (42)). */
export type Shortcut = ManagedEntity & Countable & { filter: Filter };

export function isShortcut(entity?: unknown): entity is Shortcut {
  return (
    isManagedEntity(entity) &&
    "filter" in entity &&
    isFilter((entity as Shortcut).filter)
  );
}

// ── Import ───────────────────────────────────────────────────────────────────

/** Feed import result. Failed entries are counted; raw details stay in native logs. */
export type ImportResult<T> = {
  added: T[];
  skipped: string[];
  failed: number;
};

/**
 * Payload of a native-triggered import/export completion event. Import/export
 * are orchestrated on the native side (no webview command — see
 * docs/architecture/security/command_surface.md); the outcome is delivered by event, with
 * `result` present on success and `error` present on failure.
 */
export type ImportOutcome<T> = {
  result: ImportResult<T> | null;
  error: AppError | null;
};

/** An article in Imported, with the date of the import that lists it. */
export type ImportedEntry = { entry: Entry; importedAt: string };

export type BookmarkImportOutcome = {
  result: { added: string[]; updated: string[]; failed: number } | null;
  error: AppError | null;
};

export type ExportOutcome = {
  error: AppError | null;
};

// ── Navigation ───────────────────────────────────────────────────────────────

export type NavigationState = {
  historyPeriod?: HistoryPeriod;
  openingOrigin?: "history" | "ordinary";
  openingRevision?: number;
  localHistoryReplay?: boolean;
  savedArticleOnly?: boolean;
  openingFeedId?: Feed["id"];
  /** Undefined: another scope; []: all Entries in Tags browsing. */
  tagIds?: string[];
  /** Selection-only identity update; list membership refresh waits for explicit navigation. */
  tagSelectionRevision?: number;
  topicId?: Topic["id"];
  feedId?: Feed["id"];
  siteHostname?: Site["id"];
  smartFolderId?: string;
  shortcutId?: Shortcut["id"];
  articleScopeId?: Entry["id"];
  entryId?: Entry["id"];
  entryResourceReference?: Entry["reference"];
  annotationId?: Annotation["id"];
  url?: Entry["url"];
  mimeType?: string;
  /** The article view last shown for this history entry. Undefined: use the current default. */
  articleView?: HtmlReaderView;
};

// ── Article diagnostics ──────────────────────────────────────────────────────

export type ArticleDiagnosticOutcome =
  | "started"
  | "succeeded"
  | "failed"
  | "warning"
  | "skipped"
  | "cancelled";

export type ArticleDiagnosticStep =
  | "attempt"
  | "lookup"
  | "read"
  | "fetch"
  | "parse"
  | "readability"
  | "images"
  | "sanitize"
  | "markdown"
  | "create"
  | "save"
  | "readback"
  | "pdf_decode"
  | "render"
  | "extract";

export type ArticleDiagnostic = {
  id: string;
  startedAtMs: number;
  mode: string;
  outcome: ArticleDiagnosticOutcome | null;
  events: {
    elapsedMs: number;
    source: string;
    step: string;
    outcome: ArticleDiagnosticOutcome;
    code: string;
    detail: string;
    download?: {
      loaderLabel: string;
      sourceUrl: string;
      currentUrl: string | null;
      downloadUrl: string;
      destination: string | null;
      success: boolean | null;
    };
  }[];
  droppedEvents: number;
};

export type FeedRefreshFailure = {
  id: string;
  title: string;
  code: AppError["code"];
  message: string;
};
/** A feed Add Feed saved. A new or retried feed also carries its articles from the
 * saved Atom, which the index may not hold yet. */
export type AddedFeed = {
  feed: Feed;
  entries?: Entry[];
};
/** The articles Add Feed returned for the feed that was just added and selected. */
export type NewFeedList = {
  feedId: string;
  entries: Entry[];
};
export type FeedRefreshOutcome = {
  feeds: Feed[];
  failures: FeedRefreshFailure[];
};
