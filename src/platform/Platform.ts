import type {
  HistoryPeriod,
  HistoryNavigationEdit,
  HistoryNavigationPosition,
  HistoryNavigationResult,
  VisitedEntry,
  SavedHistoryDestination,
} from "../readingHistory";
import type { LibraryFilter, LibraryMatches } from "../libraryFilter";
import type { FetchSettings, FetchSettingChange } from "./fetchSettings";
import type { CollectionFilter } from "../collectionFilter";
import type { Counts } from "../utils/collectionCounts";
import type { ImageRecovery } from "../text/imageReferences";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { createContext, useContext } from "react";
import type {
  Tag,
  TagSnapshot,
  EntryTagChange,
  AnnotationTagChange,
  ArticleDiagnostic,
  ArticleDiagnosticOutcome,
  ArticleDiagnosticStep,
  Annotation,
  Article,
  Ranked,
  AddedFeed,
  Entry,
  Feed,
  FeedRefreshOutcome,
  Filter,
  HtmlReaderView,
  ImportOutcome,
  BookmarkImportOutcome,
  ImportedEntry,
  ExportOutcome,
  ManagedEntity,
  ListEntity,
  AllEntitiesCounts,
  Site,
  Topic,
  TopicSort,
} from "../types";

import type {
  FavoriteTarget,
  FavoriteNode,
  FavoriteEdit,
  FavoriteChange,
  FavoriteMenuItem,
} from "../favorites";
import type {
  SmartFolder,
  SmartFolderEdit,
  SmartFolderEvaluation,
} from "../smartFolders";

type ProcessedArticle = {
  title: string;
  markdown: string;
  favicon: string | null;
  imageData: Record<string, string>;
};

export type ArticleLoadResult = {
  mimeType: string;
  article?: ProcessedArticle | null;
  /** Addresses of the page's icons, for the call that saves the article. */
  faviconCandidates?: string[];
  pdfBase64?: string | null;
  pdfEntryId?: string;
};

export type LoaderClosed = {
  loaderUrl: string;
  pageUrl: string;
  samePage: boolean;
  captureId: string | null;
  processing: boolean;
  article: ProcessedArticle | null;
  error: unknown;
};

export type HistoryDirection = "back" | "forward";

export type HistoryNavigationAvailability = {
  canGoBack: boolean;
  canGoForward: boolean;
};

export type CreateTopicInput = Omit<
  Topic,
  | "id"
  | "createdAt"
  | "unreadCount"
  | "savedCount"
  | "entryCount"
  | "isFavorite"
  | "__kind"
  | "members"
>;

export type LibraryReadOnlyCause =
  | "older"
  | "newer"
  | "unversioned"
  | "pending_upgrade"
  | "pending_other_version"
  | "invalid_metadata"
  | "lock_unavailable";
export type CopiedLibrary = {
  name: string;
  isOpen: boolean;
  contents: "library" | "unsupported_library" | "empty" | "other";
};

export type LibraryStatus = {
  path: string;
  appVersion: string;
  storedVersion: string | null;
  pendingTarget: string | null;
  readOnlyCause: LibraryReadOnlyCause | null;
  metadataError: string | null;
  openBlocked: boolean;
};
export type LibraryUpgrade =
  | { state: "idle" }
  | {
      state: "running";
      progress: {
        phase: "backing_up" | "preparing" | "converting" | "finishing";
        converted: number;
        unchanged: number;
        reconciled: number;
      } | null;
    }
  | {
      state: "failed";
      message: string;
      errors: string[];
      readError?: string | null;
    }
  | {
      state: "succeeded";
      readError?: string | null;
      report: {
        converted: number;
        unchanged: number;
        reconciled: number;
        /** Article files left unconverted because of a conflicting `comment` in them. */
        skipped: string[];
        errors: string[];
      };
    };

export interface Platform {
  retainErrorNotification(
    notification: import("../errorConsole").ErrorNotification
  ): Promise<string>;
  readErrorConsole(): Promise<import("../errorConsole").ErrorConsoleSnapshot>;
  openErrorConsole(groupId?: string | null): Promise<void>;
  onErrorConsoleChanged(callback: () => void): Promise<UnlistenFn>;
  onError(
    callback: (error: import("./errors").AppError) => void
  ): Promise<UnlistenFn>;
  // Window
  setWindowTitle(title: string): Promise<void>;
  quitApp(): Promise<void>;
  /** Wait for pending edits before closing; false keeps the window open. */
  onWindowCloseRequested(callback: () => Promise<boolean>): Promise<UnlistenFn>;

  openFileDialog(
    directory: boolean,
    multiple?: boolean
  ): Promise<string | null>;

  openUrl(url: string): Promise<void>;

  // Library
  getLibrary(): Promise<string>;
  getLibraryStatus(): Promise<LibraryStatus>;
  continueLibraryReadOnly(): Promise<void>;
  getLibraryUpgrade(): Promise<LibraryUpgrade>;
  startLibraryUpgrade(path: string, backup: boolean): Promise<LibraryUpgrade>;
  restartAfterLibraryUpgrade(): Promise<string | null>;
  /** Opens another library in place of the open one, then loads a new page. On iOS
   *  `path` is the name of a copied library. */
  setLibrary(path: string): Promise<string>;
  /** The libraries copied to an iPhone or iPad. Empty on a Mac. */
  listCopiedLibraries(): Promise<CopiedLibrary[]>;
  /** Whether this instance is read-only for the open library (another xaga
   *  instance holds the library lock). Same name as the Rust accessor, the
   *  Tauri command, and the `library:mode-changed` event payload. */
  isLibraryReadOnly(): Promise<boolean>;

  // Feeds
  listFeeds(signal: AbortSignal): Promise<Feed[]>;
  addFeed(
    signal: AbortSignal,
    feedUrl: string,
    savedId?: string
  ): Promise<AddedFeed>;
  refreshAllFeeds(signal: AbortSignal): Promise<FeedRefreshOutcome>;
  updateFeedSettings(
    signal: AbortSignal,
    feedId: string,
    title: string,
    articleView: Feed["articleView"]
  ): Promise<Feed>;
  deleteFeed(signal: AbortSignal, feedUrl: string): Promise<string>;

  // Sites (derived from Entry URLs)
  listSites(signal: AbortSignal): Promise<Site[]>;
  listSiteEntries(
    signal: AbortSignal,
    hostname: string,
    filter: Filter
  ): Promise<Entry[]>;

  // Startup
  embeddingStartupState(): Promise<EmbeddingStartupStatus>;
  requestModelDownload(): Promise<void>;
  setDocumentIndexing(enabled: boolean): Promise<void>;
  getIndexStatus(): Promise<IndexStatus>;
  onIndexStatusChanged(
    callback: (status: IndexStatus) => void
  ): Promise<UnlistenFn>;
  getIndexRebuild(): Promise<RebuildState>;
  estimateIndexRebuild(): Promise<RebuildEstimate>;
  /** Deletes the index and resolves once the new one is being filled. */
  rebuildIndex(): Promise<void>;
  onIndexRebuildChanged(
    callback: (rebuild: RebuildState) => void
  ): Promise<UnlistenFn>;
  getReadingHistoryEnabled(): Promise<boolean>;
  setReadingHistoryEnabled(enabled: boolean): Promise<void>;
  hasSavedReadingHistory(): Promise<boolean>;
  clearReadingHistory(): Promise<void>;
  onReadingHistoryEnabled(
    callback: (enabled: boolean) => void
  ): Promise<UnlistenFn>;
  onReadingHistoryCleared(callback: () => void): Promise<UnlistenFn>;
  /** Resolves to the recorded visit's time, or null when nothing was recorded. */
  recordHistoryVisit(
    entryId: string,
    articleView?: HtmlReaderView
  ): Promise<string | null>;
  getHistoryNavigation(): Promise<HistoryNavigationPosition>;
  findHistoryDestination(
    cursor: number,
    forward: boolean
  ): Promise<SavedHistoryDestination | null>;
  editHistoryNavigation(
    edit: HistoryNavigationEdit
  ): Promise<HistoryNavigationResult | null>;
  listHistoryYears(): Promise<number[]>;
  listHistoryEntries(
    signal: AbortSignal,
    period: HistoryPeriod,
    asOf: string,
    filter: CollectionFilter,
    text: string,
    libraryFilter?: LibraryFilter
  ): Promise<VisitedEntry[]>;
  /** The items a library filter matches, and how many each Collection lists. */
  matchLibrary(
    signal: AbortSignal,
    libraryFilter: LibraryFilter,
    filter: CollectionFilter,
    periods: HistoryPeriod[],
    asOf: string
  ): Promise<LibraryMatches>;
  /** How many articles each period lists under a filter, in the order requested. */
  countHistoryEntries(
    signal: AbortSignal,
    periods: HistoryPeriod[],
    asOf: string,
    filter: CollectionFilter
  ): Promise<number[]>;
  onEmbeddingStartupChanged(
    callback: (status: EmbeddingStartupStatus) => void
  ): Promise<UnlistenFn>;
  getModelDownloadPrompt(): Promise<boolean>;
  setModelDownloadPrompt(value: boolean): Promise<void>;

  // Entries
  listEntries(
    signal: AbortSignal,
    feedUrl: string,
    filter: Filter
  ): Promise<Entry[]>;
  listAllEntities(signal: AbortSignal, filter: Filter): Promise<ListEntity[]>;
  getAllEntitiesCounts(): Promise<AllEntitiesCounts>;
  markEntryRead(signal: AbortSignal, id: string): Promise<Entry>;
  /** Marks many Entries read, returning the failures of those it could not. */
  markEntriesRead(
    signal: AbortSignal,
    ids: string[]
  ): Promise<(import("./errors").AppError & { target: Entry["id"] })[]>;
  markEntryUnread(signal: AbortSignal, id: string): Promise<Entry>;

  // Articles
  createArticleDiagnostic(mode: string): Promise<string>;
  addArticleDiagnosticEvent(
    id: string,
    step: ArticleDiagnosticStep,
    outcome: ArticleDiagnosticOutcome,
    code: string
  ): Promise<void>;
  getArticleDiagnostic(id: string): Promise<ArticleDiagnostic | null>;
  readEntry(signal: AbortSignal, id: string): Promise<Entry>;
  openStoredPdf(url: string, entryId?: string): Promise<void>;
  readStoredPdf(
    signal: AbortSignal,
    url: string
  ): Promise<{ pdfBase64?: string | null; pdfEntryId?: string } | null>;
  readStoredPdfById(
    signal: AbortSignal,
    id: string
  ): ReturnType<Platform["readStoredPdf"]>;
  loadArticle(
    signal: AbortSignal,
    url: string,
    keepOpen?: boolean,
    diagnosticId?: string
  ): Promise<ArticleLoadResult>;
  findArticle(
    signal: AbortSignal,
    url: string,
    diagnosticId?: string
  ): Promise<Article | null>;
  // `imageData` maps each downloaded image's remote URL to its `data:` bytes (from
  // processEntry); the backend writes files and uses local body URLs only for
  // successful writes. Omit/empty when saving without newly downloaded images.
  saveArticle(
    signal: AbortSignal,
    article: Article,
    imageData?: Record<string, string>,
    diagnosticId?: string,
    faviconCandidates?: string[]
  ): Promise<Article>;
  readArticle(
    signal: AbortSignal,
    id: string,
    diagnosticId?: string
  ): Promise<Article>;
  /** Reads article content and annotations without an incidental mark-read. */
  readArticleScope(signal: AbortSignal, id: string): Promise<Article>;
  /** Usable author names the saved Feeds hold for the article, in source order. */
  readArticleAuthors(signal: AbortSignal, id: string): Promise<string[]>;
  /** Imported articles outside Trash, latest import first. */
  listImportedEntries(
    signal: AbortSignal,
    filter: CollectionFilter
  ): Promise<ImportedEntry[]>;
  /** Takes articles out of Imported. Returns those that could not be saved. */
  clearImported(ids: string[]): ReturnType<Platform["markEntriesRead"]>;
  listTrashedEntries(signal: AbortSignal): Promise<Entry[]>;
  setArticleTrashed(id: string, trashed: boolean): Promise<Article>;
  emptyTrash(ids: string[]): Promise<string[]>;
  // Resolves an entry's stored `../images/…` references to `data:` URIs for
  // rendering, index-aligned with `refs`. A `null` at index i means that
  // reference did not resolve (missing/oversize/foreign) and its `src` should be
  // left as-is.
  recoverEntryImages(
    signal: AbortSignal,
    id: string,
    recovery: ImageRecovery,
    diagnosticId?: string
  ): Promise<Article>;
  readEntryImages(
    signal: AbortSignal,
    id: string,
    refs: string[]
  ): Promise<(string | null)[]>;
  // `__kind` is minted at the boundary (toArticle), not caller-supplied,
  // so it's omitted from the input. Tactical fix — see TECH_DEBT.md
  // "Frontend type branding (`__kind`)".
  createArticle(
    signal: AbortSignal,
    article: Omit<Article, "id" | "createdAt" | "__kind" | "isFavorite">,
    imageData?: Record<string, string>,
    diagnosticId?: string,
    faviconCandidates?: string[]
  ): Promise<Article>;

  // Annotations
  addAnnotation(
    signal: AbortSignal,
    annotation: Omit<Annotation, "createdAt" | "updatedAt" | "__kind">
  ): Promise<Article>;
  /** Replaces an annotation under a new id in one atomic write — the color-change path
   * (a color change is delete/create, not an update). `annotation.id` is the new id. */
  replaceAnnotation(
    signal: AbortSignal,
    oldId: string,
    annotation: Omit<Annotation, "createdAt" | "updatedAt" | "__kind">,
    preserveComment?: boolean
  ): Promise<Article>;
  setArticleComment(
    id: string,
    annotationId: string | undefined,
    comment: string | null
  ): Promise<Article>;
  deleteAnnotation(
    signal: AbortSignal,
    annotation: Pick<Annotation, "id" | "reference">
  ): Promise<Article>;

  // Topics
  createTopic(signal: AbortSignal, topic: CreateTopicInput): Promise<Topic>;
  saveTopic(signal: AbortSignal, topic: Topic): Promise<Topic>;
  /** `smartFolderIds` are the affected folders the user was shown. */
  deleteTopic(
    signal: AbortSignal,
    id: string,
    smartFolderIds: string[]
  ): Promise<void>;
  listTopics(signal: AbortSignal): Promise<Topic[]>;
  readTopic(signal: AbortSignal, id: string): Promise<Topic>;
  listSimilarTopics(
    signal: AbortSignal,
    id: string
  ): Promise<Pick<Topic, "id" | "title">[] | null>;
  listTopicEntities(
    signal: AbortSignal,
    id: string,
    filter: Filter,
    sort: TopicSort
  ): Promise<ListEntity[]>;
  // Bookmarks
  addBookmark(
    signal: AbortSignal,
    id: string,
    color: string
  ): Promise<{ entry: Entry; indexUpdated: boolean }>;
  deleteBookmark(
    signal: AbortSignal,
    id: string
  ): Promise<{ entry: Entry; indexUpdated: boolean }>;

  // Embedding queries
  queryByEntity(
    signal: AbortSignal,
    id: string,
    filter?: Filter,
    minSimilarity?: number | null,
    maxSimilarity?: number | null,
    limit?: number | null
  ): Promise<Ranked<ManagedEntity>[]>;

  queryByText(
    signal: AbortSignal,
    text: string,
    filter?: Filter,
    minSimilarity?: number | null,
    maxSimilarity?: number | null,
    limit?: number | null
  ): Promise<Ranked<ManagedEntity>[]>;

  searchSimilarTopics(
    signal: AbortSignal,
    title: string,
    summary: string
  ): Promise<Topic[]>;

  // Theme
  getTheme(): Promise<string>;
  setTheme(theme: string): Promise<void>;
  /**
   * The user's system accent as `#rrggbb`, or null where the platform has none.
   * WebKit does not expose the accent to web content, so the host supplies it.
   */
  getSystemAccent(): Promise<string | null>;

  // Settings
  getFetchSettings(): Promise<FetchSettings>;
  setFetchSetting(change: FetchSettingChange): Promise<void>;
  getImportMaxBytes(): Promise<number>;
  setImportMaxBytes(value: number): Promise<void>;
  getRefreshOnStartup(): Promise<boolean>;
  setRefreshOnStartup(value: boolean): Promise<void>;
  getHtmlReaderPrefs(): Promise<{
    fontFamily: string;
    fontSize: number;
    lineHeight: number;
  }>;
  setHtmlReaderFontFamily(value: string): Promise<void>;
  setHtmlReaderFontSize(value: number): Promise<void>;
  setHtmlReaderLineHeight(value: number): Promise<void>;
  /** Checks the native View menu's item for the current filter. */
  setCollectionFilterMenu(value: CollectionFilter): Promise<void>;
  onCollectionFilterSelected(
    callback: (value: CollectionFilter) => void
  ): Promise<UnlistenFn>;
  getShowSidebar(): Promise<boolean>;
  setShowSidebar(value: boolean): Promise<void>;
  getShowInspector(): Promise<boolean>;
  setShowInspector(value: boolean): Promise<void>;
  /** Whether Xaga's accessibility changes apply over the macOS colors. */
  getXagaColors(): Promise<boolean>;
  setXagaColors(value: boolean): Promise<void>;

  // Events
  onOpenLibrary(callback: () => void): Promise<UnlistenFn>;
  onFeedsImported(
    callback: (outcome: ImportOutcome<Feed>) => void
  ): Promise<UnlistenFn>;
  onFeedsExported(
    callback: (outcome: ExportOutcome) => void
  ): Promise<UnlistenFn>;
  onBookmarksImported(
    callback: (outcome: BookmarkImportOutcome) => void
  ): Promise<UnlistenFn>;
  onBookmarksExported(
    callback: (outcome: ExportOutcome) => void
  ): Promise<UnlistenFn>;
  onFeedRefreshed(callback: (feed: Feed) => void): Promise<UnlistenFn>;
  /** Fires once after `refresh_all_feeds` completes (not per feed). */
  onFeedsRefreshed(callback: () => void): Promise<UnlistenFn>;
  onLibraryModeChanged(
    callback: (isLibraryReadOnly: boolean) => void
  ): Promise<UnlistenFn>;
  onUnreadChanged(callback: (entries: Entry[]) => void): Promise<UnlistenFn>;
  /** An article's bookmark color, or whether the article has a comment, changed. */
  onBookmarkChanged(callback: (entry: Entry) => void): Promise<UnlistenFn>;
  onAnnotationChanged(
    callback: (entity: ListEntity) => void
  ): Promise<UnlistenFn>;
  onAnnotationReplaced(
    callback: (replacement: { oldId: string; entity: ListEntity }) => void
  ): Promise<UnlistenFn>;
  onAnnotationDeleted(callback: (id: string) => void): Promise<UnlistenFn>;
  onFaviconChanged(callback: (article: Article) => void): Promise<UnlistenFn>;
  onEmbeddingsChanged(callback: () => void): Promise<UnlistenFn>;
  onSetTheme(callback: (theme: string) => void): Promise<UnlistenFn>;
  onShowSidebar(callback: (show: boolean) => void): Promise<UnlistenFn>;
  onLoaderClosed(callback: (data: LoaderClosed) => void): Promise<UnlistenFn>;
  onFind(callback: () => void): Promise<UnlistenFn>;
  setFindEnabled(enabled: boolean): Promise<void>;
  /** Reports which native History menu directions the main window can take. */
  setHistoryNavigation(
    availability: HistoryNavigationAvailability
  ): Promise<void>;
  onHistoryNavigate(
    callback: (direction: HistoryDirection) => void
  ): Promise<UnlistenFn>;
  setFavoritesMenu(items: FavoriteMenuItem[]): Promise<void>;
  onFavoriteMenuSelected(callback: (key: string) => void): Promise<UnlistenFn>;
  onShutdown(callback: () => void): Promise<UnlistenFn>;
  /** `true` while another library opens, and `false` if it could not be opened. */
  onLibrarySwitching(callback: (active: boolean) => void): Promise<UnlistenFn>;
  onClearHistory(callback: () => void): Promise<UnlistenFn>;
  clearWebviewHistory(): Promise<void>;

  // Privacy
  getAllowedDomains(): Promise<string[]>;
  setAllowedDomains(domains: string[]): Promise<void>;

  // HTML reader view preference
  getHtmlReaderView(): Promise<string>;
  setHtmlReaderView(view: HtmlReaderView): Promise<void>;
  onHtmlReaderView(
    callback: (view: HtmlReaderView) => void
  ): Promise<UnlistenFn>;
  onHtmlReaderViewChangedFromSettings(
    callback: (view: HtmlReaderView) => void
  ): Promise<UnlistenFn>;

  readAnnotationTags(
    signal: AbortSignal,
    entryId: string,
    annotationId: string
  ): Promise<string[]>;
  setAnnotationTag(
    entryId: string,
    annotationId: string,
    tagId: string,
    assigned: boolean
  ): Promise<AnnotationTagChange>;
  onAnnotationTagsChanged(
    callback: (change: AnnotationTagChange) => void
  ): Promise<UnlistenFn>;
  readEntryTags(signal: AbortSignal, id: string): Promise<string[]>;
  setEntryTag(
    id: string,
    tagId: string,
    assigned: boolean
  ): Promise<EntryTagChange>;
  onEntryTagsChanged(
    callback: (change: EntryTagChange) => void
  ): Promise<UnlistenFn>;
  listTagEntities(
    signal: AbortSignal,
    tagIds: string[],
    filter?: Filter
  ): Promise<ListEntity[]>;
  countTagUnread(signal: AbortSignal, tagIds: string[]): Promise<number>;
  /** The counts of every Tag that has an unread or Saved item. */
  countTags(signal: AbortSignal): Promise<({ id: string } & Counts)[]>;
  readTagStatus(signal: AbortSignal): Promise<TagSnapshot>;
  renameTag(id: string, name: string): Promise<TagSnapshot>;
  deleteTag(id: string, smartFolderIds: string[]): Promise<TagSnapshot>;
  mergeTags(
    sourceId: string,
    destinationId: string,
    losingId: string,
    smartFolderIds: string[]
  ): Promise<TagSnapshot>;
  /** The identity a merge accepted now would retire. */
  previewTagMerge(sourceId: string, destinationId: string): Promise<string>;

  listSmartFolders(signal: AbortSignal): Promise<SmartFolder[]>;
  listSmartFoldersReferencing(reference: {
    topicId?: string;
    tagId?: string;
  }): Promise<SmartFolder[]>;
  editSmartFolder(edit: SmartFolderEdit): Promise<void>;
  evaluateSmartFolder(
    signal: AbortSignal,
    id: string,
    includeEntities: boolean
  ): Promise<SmartFolderEvaluation>;
  onSmartFoldersChanged(callback: () => void): Promise<UnlistenFn>;
  onTagsChanged(callback: (snapshot: TagSnapshot) => void): Promise<UnlistenFn>;
  createTag(name: string): Promise<Tag>;
  /** Asks the user where to save the Tag's articles. Resolves when the save dialog
   *  opens; `onBookmarksExported` reports the outcome. */
  exportTaggedArticles(tagId: string): Promise<void>;
  onTagCreated(callback: (tag: Tag) => void): Promise<UnlistenFn>;

  // Membership is owned by the library favorite store and projected onto targets.
  listFavorites(signal: AbortSignal): Promise<FavoriteNode[]>;
  organizeFavorites(edit: FavoriteEdit): Promise<void>;
  /** The counts of every folder in Favorites. Each counts an item once. */
  countFolders(
    signal: AbortSignal,
    asOf: string
  ): Promise<({ id: string } & Counts)[]>;
  /** What the Collections and articles in a folder list, each item once, newest first. */
  listFolderEntities(
    signal: AbortSignal,
    id: string,
    filter: Filter,
    asOf: string
  ): Promise<ListEntity[]>;
  setFavorite(
    target: FavoriteTarget,
    favorited: boolean,
    placement?: import("../favorites").FavoritePlacement
  ): Promise<void>;
  onFavoriteChanged(
    callback: (change: FavoriteChange) => void
  ): Promise<UnlistenFn>;
  listFavoriteEntries(signal: AbortSignal): Promise<Entry[]>;

  // Persisted preferences
  getPublisherJavascriptAllowed(): Promise<boolean>;
  getIndexedDbAllowed(): Promise<boolean>;
  setPublisherJavascriptAllowed(value: boolean): Promise<void>;
  setIndexedDbAllowed(value: boolean): Promise<void>;
  getPersistMainWindowView(): Promise<boolean>;
  setPersistMainWindowView(value: boolean): Promise<void>;
  getEasyPrivacyEnabled(): Promise<boolean>;
  setEasyPrivacyEnabled(value: boolean): Promise<void>;
  getRemoteImagesAllowed(): Promise<boolean>;
  setRemoteImagesAllowed(value: boolean): Promise<void>;
  getLoadRemoteImage(): Promise<boolean>;
  setLoadRemoteImage(value: boolean): Promise<void>;
  getInlinePdfReader(): Promise<boolean>;
  setInlinePdfReader(value: boolean): Promise<void>;
  onInlinePdfReaderChanged(
    callback: (value: boolean) => void
  ): Promise<UnlistenFn>;

  // Settings sync (main window receives these when settings window saves)
  onThemeChangedFromSettings(
    callback: (theme: string) => void
  ): Promise<UnlistenFn>;
  onXagaColorsChanged(callback: (value: boolean) => void): Promise<UnlistenFn>;
  onHtmlReaderFontFamilyChanged(
    callback: (value: string) => void
  ): Promise<UnlistenFn>;
  onHtmlReaderFontSizeChanged(
    callback: (value: number) => void
  ): Promise<UnlistenFn>;
  onHtmlReaderLineHeightChanged(
    callback: (value: number) => void
  ): Promise<UnlistenFn>;
  onRefreshOnStartupChanged(
    callback: (value: boolean) => void
  ): Promise<UnlistenFn>;
}

/** Whether the library index can be read, apart from the search model's state. While a
 *  first build or a rebuild is unfinished, `missing` is what it still has to add. */
export type IndexStatus =
  | { state: "off" | "preparing" | "not_built" | "failed" }
  | { state: "ready"; missing: "nothing" | "rows" | "vectors" };

/** The rebuild of the library index. Rows make lists and counts complete, and vectors
 *  then make search, related items, and Topics complete. */
export type RebuildState =
  | { state: "idle" | "preparing" | "failed" }
  | { state: "rows" | "vectors"; done: number; total: number };

export interface RebuildEstimate {
  /** Saved items in the library, including Trash. */
  records: number;
  rowSeconds: number;
  vectorSeconds: number;
}

export type EmbeddingStartupState =
  | "loading"
  | "awaiting_library_choice"
  | "disabled"
  | "missing"
  | "validating"
  | "installing"
  | "downloading"
  | "download_failed"
  | "download_busy"
  | "initializing"
  | "invalid_removed"
  | "invalid_busy"
  | "invalid_retained"
  | "invalid_replaced"
  | "available"
  | "unavailable";

export interface EmbeddingStartupStatus {
  state: EmbeddingStartupState;
  filename?: string | null;
  bytesReceived?: number;
  totalBytes?: number | null;
  error?: string | null;
  diagnosticId?: string | null;
}

export const PlatformContext = createContext<Platform | null>(null);

export function usePlatform(): Platform {
  const context = useContext(PlatformContext);

  if (!context) {
    throw new Error("usePlatform must be used inside PlatformContext.Provider");
  }

  return context;
}
