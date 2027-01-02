import type {
  HistoryPeriod,
  HistoryNavigationEdit,
  HistoryNavigationPosition,
  HistoryNavigationResult,
  VisitedEntry,
  SavedHistoryDestination,
} from "../readingHistory";
import { historyPeriodId } from "../readingHistory";
import type { LibraryFilter, LibraryMatches } from "../libraryFilter";
import { z, type ZodType } from "zod";
import {
  isNativeAppError,
  AddedFeedSchema,
  AnnotationReplacementSchema,
  ArticleSchema,
  BookmarkResultSchema,
  CountSchema,
  DiagnosticIdSchema,
  EmbeddedEntitySchema,
  EntriesSchema,
  EntryFailuresSchema,
  EntrySchema,
  ErrorConsoleSnapshotSchema,
  FavoritesSchema,
  FeedImportOutcomeSchema,
  FeedRefreshOutcomeSchema,
  FeedSchema,
  HistoryCountsSchema,
  HistoryNavigationResultSchema,
  ImportedEntriesSchema,
  FolderCountsSchema,
  LibraryMatchesSchema,
  ListEntitiesSchema,
  ListEntitySchema,
  ReadEntryImagesSchema,
  SavedHistoryDestinationSchema,
  SimilarTopicsSchema,
  SitesSchema,
  SmartFolderEvaluationSchema,
  SmartFoldersSchema,
  TagCountsSchema,
  TagIdsSchema,
  TagSchema,
  TagSnapshotSchema,
  TopicSchema,
  VisitedEntriesSchema,
} from "./native/payloads";
import { sanitizeUserText } from "../text/sanitizeText";
import type { FetchSettings, FetchSettingChange } from "./fetchSettings";
import type { CollectionFilter } from "../collectionFilter";
import type {
  AnnotationTagChange,
  EntryTagChange,
  Tag,
  TagSnapshot,
} from "../domain";
import type {
  FavoriteTarget,
  FavoriteNode,
  FavoriteEdit,
  FavoriteChange,
  FavoriteMenuItem,
} from "../favorites";
import type { ImageRecovery } from "../text/imageReferences";
import { errorCode, type AppError as SerializedAppError } from "./errors";
import { emitDocumentConflict } from "../events/documentConflict";
import { invoke as nativeInvoke } from "@tauri-apps/api/core";
import {
  listen as nativeListen,
  type EventCallback,
  type Options,
  type UnlistenFn,
} from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";

import type { AppEvent, DomainEvent } from "./events";
import {
  allEntitiesCountsSchema,
  annotationTagChangeSchema,
  articleDiagnosticSchema,
  bookmarkImportOutcomeSchema,
  collectionFilterSchema,
  embeddingStartupStatusSchema,
  entryTagChangeSchema,
  exportOutcomeSchema,
  favoriteEditSchema,
  favoriteStatusChangeSchema,
  fetchSettingsSchema,
  htmlReaderPrefsSchema,
  indexStatusSchema,
  copiedLibrarySchema,
  libraryStatusSchema,
  libraryUpgradeSchema,
  loadArticleResultSchema,
  loaderClosedSchema,
  navigationPositionSchema,
  rebuildEstimateSchema,
  rebuildStateSchema,
} from "./native/generated/schemas";
import type {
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
import { sanitizeText } from "../text/sanitizeText";
import { abortable, decorate, logged } from "../utils/Decorator";
import Logger from "../utils/Logger";
import type {
  ArticleLoadResult,
  CreateTopicInput,
  HistoryDirection,
  HistoryNavigationAvailability,
  LoaderClosed,
  Platform,
  RebuildEstimate,
  IndexStatus,
  RebuildState,
} from "./Platform";
import type {
  SmartFolder,
  SmartFolderEdit,
  SmartFolderEvaluation,
} from "../smartFolders";

const logger = Logger.getLogger("TauriPlatform");

function parseNativePayload<T>(
  name: string,
  schema: ZodType<T>,
  value: unknown
) {
  const result = schema.safeParse(value);
  if (!result.success) {
    const id =
      value && typeof value === "object" && "id" in value
        ? value.id
        : undefined;
    // A rejected payload can contain arbitrary strings. Only log UUID-shaped
    // identifiers and schema issue codes, which contain no input values.
    const safeId =
      typeof id === "string" &&
      id.length === 36 &&
      /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id)
        ? id
        : undefined;
    logger.warn("Rejected native payload", {
      name,
      id: safeId,
      codes: result.error.issues.map(({ code }) => code),
    });
  }
  return result;
}

function parseNativeItems<T>(
  name: string,
  schema: ZodType<T>,
  values: unknown[]
): T[] {
  return values.flatMap((value) => {
    const result = parseNativePayload(name, schema, value);
    return result.success ? [result.data] : [];
  });
}

// Accept only the names Rust raises, so a listener cannot wait for an event that
// is never sent.
function listen<T>(
  name: AppEvent | DomainEvent,
  handler: EventCallback<T>,
  options?: Options
): Promise<UnlistenFn> {
  return nativeListen<T>(name, handler, options);
}

const sanitizeOptional = (text: string | null | undefined): string | null =>
  text == null ? null : sanitizeUserText(text);

/** Deliver an event's payload once it matches its schema; log and drop it otherwise. */
function listenPayload<T>(
  name: AppEvent | DomainEvent,
  schema: ZodType<T>,
  callback: (payload: T) => void,
  options?: Options
): Promise<UnlistenFn> {
  const listener = decorate((event: { payload: unknown }) => {
    const result = parseNativePayload(name, schema, event.payload);
    if (result.success) callback(result.data);
  }).with(logged, { logger, name });
  return listen<unknown>(name, listener, options);
}

listen<string>("loader:will-unload" satisfies AppEvent, (e) => {
  console.log("[diagnostic] loader:will-unload", e.payload);
});

// Preserve the command and its existing target when a native failure reaches
// the shared sink. No new notifications are created here.
async function invoke<T>(...call: Parameters<typeof nativeInvoke>): Promise<T> {
  const [command, args] = call;
  try {
    return await nativeInvoke<T>(...call);
  } catch (error) {
    if (isNativeAppError(error)) {
      const values =
        args && !Array.isArray(args) && !(args instanceof ArrayBuffer)
          ? (args as Record<string, unknown>)
          : {};
      const record =
        values.entry ??
        values.article ??
        values.feed ??
        values.topic ??
        values.annotation;
      const id =
        values.id ??
        values.url ??
        values.entryId ??
        values.articleId ??
        values.feedId ??
        (record && typeof record === "object"
          ? ((record as { id?: unknown; url?: unknown }).id ??
            (record as { url?: unknown }).url)
          : undefined);
      throw {
        ...error,
        operation: command,
        ...(typeof id === "string" ? { target: id } : {}),
      };
    }
    throw error;
  }
}

function documentSave(kind: "entry" | "topic", id: string): typeof invoke {
  return async (...args) => {
    try {
      return await invoke(...args);
    } catch (error) {
      if (errorCode(error) === `${kind}:external-edit`) {
        emitDocumentConflict({ kind, id });
      }
      throw error;
    }
  };
}

/** The Entries that a bulk action could not save. */
function entryFailures(operation: string, result: unknown) {
  return EntryFailuresSchema.parse(result).map(({ id, error }) => {
    if (errorCode(error) === "entry:external-edit") {
      emitDocumentConflict({ kind: "entry", id });
    }
    return { ...error, operation, target: id };
  });
}

export class TauriPlatform implements Platform {
  async retainErrorNotification(
    notification: import("../errorConsole").ErrorNotification
  ) {
    return invoke<string>("retain_error_notification", { notification });
  }
  async readErrorConsole() {
    return ErrorConsoleSnapshotSchema.parse(await invoke("read_error_console"));
  }
  async openErrorConsole(groupId: string | null = null) {
    await invoke("open_error_console", { groupId });
  }
  async onErrorConsoleChanged(callback: () => void) {
    return listen("error-console:changed" satisfies AppEvent, callback, {
      target: { kind: "WebviewWindow", label: getCurrentWindow().label },
    });
  }

  async onError(
    callback: (error: SerializedAppError) => void
  ): Promise<UnlistenFn> {
    const seen = new Set<string>();
    const deliver = (error: unknown) => {
      if (!isNativeAppError(error)) return;
      if (error.diagnosticId) {
        if (seen.has(error.diagnosticId)) return;
        seen.add(error.diagnosticId);
        if (seen.size > 64) seen.delete(seen.values().next().value!);
      }
      callback(error);
    };
    const name: AppEvent = "app:error";
    const unlisten = await listen<unknown>(
      name,
      (event) => deliver(event.payload),
      { target: { kind: "WebviewWindow", label: getCurrentWindow().label } }
    );
    try {
      const pending = await invoke<unknown[]>("take_ui_errors");
      pending.forEach(deliver);
    } catch (error) {
      unlisten();
      throw error;
    }
    return unlisten;
  }

  // Window --------------------------------------------------------------------

  async onWindowCloseRequested(
    callback: () => Promise<boolean>
  ): Promise<UnlistenFn> {
    return getCurrentWindow().onCloseRequested(async (event) => {
      if (!(await callback())) event.preventDefault();
    });
  }

  async setWindowTitle(title: string): Promise<void> {
    try {
      const win = getCurrentWindow();
      await win.setTitle(title);
    } catch (e) {
      logger.error(e);
      throw e;
    }
  }

  openFileDialog(directory: boolean, multiple = false): Promise<string | null> {
    try {
      return open({ directory, multiple });
    } catch (e) {
      logger.error(e);
      throw e;
    }
  }

  async openUrl(url: string) {
    try {
      // Hand only web/mail URLs to the system opener. file:, javascript:, data:
      // and custom app schemes must never reach `open`, which would launch
      // Finder or a registered handler for attacker-controlled links.
      const scheme = new URL(url).protocol;
      if (scheme !== "http:" && scheme !== "https:" && scheme !== "mailto:") {
        logger.error(`refusing to open URL with disallowed scheme: ${scheme}`);
        return;
      }
      return openUrl(url);
    } catch (e) {
      logger.error(e);
      throw e;
    }
  }

  // Library -------------------------------------------------------------------

  async embeddingStartupState(): Promise<
    import("./Platform").EmbeddingStartupStatus
  > {
    const name = "embedding_startup_state";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return embeddingStartupStatusSchema.parse(await invoker(name));
  }

  onEmbeddingStartupChanged(
    callback: (state: import("./Platform").EmbeddingStartupStatus) => void
  ): Promise<UnlistenFn> {
    return listenPayload(
      "embedding:startup-changed",
      embeddingStartupStatusSchema,
      callback
    );
  }

  async setDocumentIndexing(enabled: boolean): Promise<void> {
    return invoke("set_document_indexing", { enabled });
  }

  async getIndexStatus(): Promise<IndexStatus> {
    return indexStatusSchema.parse(await invoke("get_index_status"));
  }

  onIndexStatusChanged(
    callback: (status: IndexStatus) => void
  ): Promise<UnlistenFn> {
    const event: AppEvent = "index:status-changed";
    return listen(event, ({ payload }) =>
      callback(indexStatusSchema.parse(payload))
    );
  }

  async getIndexRebuild(): Promise<RebuildState> {
    return rebuildStateSchema.parse(await invoke("get_index_rebuild"));
  }

  async estimateIndexRebuild(): Promise<RebuildEstimate> {
    return rebuildEstimateSchema.parse(await invoke("estimate_index_rebuild"));
  }

  async rebuildIndex(): Promise<void> {
    return invoke("rebuild_index");
  }

  onIndexRebuildChanged(
    callback: (rebuild: RebuildState) => void
  ): Promise<UnlistenFn> {
    const event: AppEvent = "index:rebuild-changed";
    return listen(event, ({ payload }) =>
      callback(rebuildStateSchema.parse(payload))
    );
  }

  async getReadingHistoryEnabled(): Promise<boolean> {
    return z.boolean().parse(await invoke("get_reading_history_enabled"));
  }

  async setReadingHistoryEnabled(enabled: boolean): Promise<void> {
    return invoke("set_reading_history_enabled", { enabled });
  }

  async hasSavedReadingHistory(): Promise<boolean> {
    return z.boolean().parse(await invoke("has_saved_reading_history"));
  }

  async clearReadingHistory(): Promise<void> {
    return invoke("clear_reading_history");
  }

  onReadingHistoryEnabled(
    callback: (enabled: boolean) => void
  ): Promise<UnlistenFn> {
    const event: AppEvent = "history:enabled";
    return listen<boolean>(event, ({ payload }) => callback(payload));
  }

  onReadingHistoryCleared(callback: () => void): Promise<UnlistenFn> {
    const event: AppEvent = "history:cleared";
    return listen(event, () => callback());
  }

  async recordHistoryVisit(
    entryId: string,
    articleView?: HtmlReaderView
  ): Promise<string | null> {
    return z
      .string()
      .nullable()
      .parse(
        await nativeInvoke("record_history_visit", { entryId, articleView })
      );
  }

  async getHistoryNavigation(): Promise<HistoryNavigationPosition> {
    return navigationPositionSchema.parse(
      await nativeInvoke("get_history_navigation")
    );
  }

  async findHistoryDestination(
    cursor: number,
    forward: boolean
  ): Promise<SavedHistoryDestination | null> {
    return SavedHistoryDestinationSchema.nullable().parse(
      await nativeInvoke("find_history_destination", { cursor, forward })
    );
  }

  async editHistoryNavigation(
    edit: HistoryNavigationEdit
  ): Promise<HistoryNavigationResult | null> {
    return HistoryNavigationResultSchema.nullable().parse(
      await nativeInvoke("edit_history_navigation", { edit })
    );
  }

  async listHistoryYears(): Promise<number[]> {
    return z
      .array(z.number().int())
      .parse(await nativeInvoke("list_history_years"));
  }

  async countHistoryEntries(
    signal: AbortSignal,
    periods: HistoryPeriod[],
    asOf: string,
    filter: CollectionFilter
  ) {
    const result = await decorate(nativeInvoke).with(abortable, { signal })(
      "count_history_entries",
      { periods, asOf, entityFilter: filter }
    );
    return HistoryCountsSchema.length(periods.length).parse(result);
  }

  async matchLibrary(
    signal: AbortSignal,
    libraryFilter: LibraryFilter,
    filter: CollectionFilter,
    periods: HistoryPeriod[],
    asOf: string
  ): Promise<LibraryMatches> {
    const result = await decorate(nativeInvoke).with(abortable, { signal })(
      "match_library",
      { libraryFilter, entityFilter: filter, periods, asOf }
    );
    const matches = LibraryMatchesSchema.parse(result);
    return {
      ...matches,
      history: new Map(
        periods.map((period, index) => [
          historyPeriodId(period),
          matches.history[index] ?? 0,
        ])
      ),
    };
  }

  async listHistoryEntries(
    signal: AbortSignal,
    period: HistoryPeriod,
    asOf: string,
    filter: CollectionFilter,
    text: string,
    libraryFilter?: LibraryFilter
  ): Promise<VisitedEntry[]> {
    const result = await decorate(nativeInvoke).with(abortable, { signal })(
      "list_history_entries",
      {
        period,
        asOf,
        entityFilter: filter,
        text,
        ...(libraryFilter && { libraryFilter }),
      }
    );
    return VisitedEntriesSchema.parse(result);
  }

  async requestModelDownload(): Promise<void> {
    return invoke("request_model_download");
  }

  async getModelDownloadPrompt(): Promise<boolean> {
    return invoke("get_model_download_prompt");
  }

  async setModelDownloadPrompt(value: boolean): Promise<void> {
    return invoke("set_model_download_prompt", { value });
  }

  async quitApp(): Promise<void> {
    await invoke("quit_app");
  }

  async getLibraryStatus(): Promise<import("./Platform").LibraryStatus> {
    return libraryStatusSchema.parse(await invoke("get_library_status"));
  }
  async continueLibraryReadOnly(): Promise<void> {
    return invoke("continue_library_read_only");
  }
  async getLibraryUpgrade(): Promise<import("./Platform").LibraryUpgrade> {
    return libraryUpgradeSchema.parse(await invoke("get_library_upgrade"));
  }
  async startLibraryUpgrade(
    path: string,
    backup: boolean
  ): Promise<import("./Platform").LibraryUpgrade> {
    return libraryUpgradeSchema.parse(
      await invoke("start_library_upgrade", { path, backup })
    );
  }
  async restartAfterLibraryUpgrade(): Promise<string | null> {
    return invoke("restart_after_library_upgrade");
  }
  async getLibrary(): Promise<string> {
    const name = "get_library";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<string>(name);
  }

  async setLibrary(path: string): Promise<string> {
    const name = "set_library";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<string>(name, { path });
  }

  async listCopiedLibraries(): Promise<import("./Platform").CopiedLibrary[]> {
    return z
      .array(copiedLibrarySchema)
      .parse(await invoke("list_copied_libraries"));
  }

  async isLibraryReadOnly(): Promise<boolean> {
    const name = "is_library_read_only";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<boolean>(name);
  }

  // Feeds ---------------------------------------------------------------------

  async listFeeds(signal: AbortSignal): Promise<Feed[]> {
    const name = "list_feeds";
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name });

    const results = await invoker<unknown[]>(name);
    return parseNativeItems(name, FeedSchema, results);
  }

  async addFeed(
    signal: AbortSignal,
    feedUrl: string,
    savedId?: string
  ): Promise<AddedFeed> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "add_feed" });
    const result = await invoker("add_feed", {
      url: feedUrl,
      ...(savedId && { savedId }),
    });
    return AddedFeedSchema.parse(result);
  }

  async refreshAllFeeds(signal: AbortSignal): Promise<FeedRefreshOutcome> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "refresh_all_feeds" });
    const result = await invoker("refresh_all_feeds", {});
    return FeedRefreshOutcomeSchema.parse(result);
  }

  async updateFeedSettings(
    signal: AbortSignal,
    feedId: string,
    title: string,
    articleView: Feed["articleView"]
  ): Promise<Feed> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "update_feed_settings" });
    const result = await invoker("update_feed_settings", {
      id: feedId,
      title,
      articleView: articleView ?? null,
    });
    return FeedSchema.parse(result);
  }

  async deleteFeed(signal: AbortSignal, feedUrl: string): Promise<string> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "delete_feed" });

    return await invoker("delete_feed", { url: feedUrl });
  }

  // Sites ---------------------------------------------------------------------

  async listSites(signal: AbortSignal): Promise<Site[]> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "list_sites" });
    return SitesSchema.parse(await invoker("list_sites"));
  }

  async listSiteEntries(
    signal: AbortSignal,
    hostname: string,
    entityFilter: Filter = "unread"
  ): Promise<Entry[]> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "list_site_entries" });
    const results = await invoker<unknown[]>("list_site_entries", {
      hostname,
      entityFilter,
    });
    return EntriesSchema.parse(results);
  }

  // Entries -------------------------------------------------------------------

  async listEntries(
    signal: AbortSignal,
    feedUrl: string,
    filter: Filter = "unread"
  ): Promise<Entry[]> {
    const name = "list_entries";
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name });

    const results = await invoker<unknown[]>(name, {
      url: feedUrl,
      entityFilter: filter,
    });

    return parseNativeItems(name, EntrySchema, results);
  }

  async listAllEntities(
    signal: AbortSignal,
    entityFilter: Filter = "unread"
  ): Promise<ListEntity[]> {
    const name = "list_all_entities";
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name });

    const results = await invoker<unknown[]>(name, {
      entityFilter,
    });

    return parseNativeItems(name, ListEntitySchema, results);
  }

  async getAllEntitiesCounts(): Promise<AllEntitiesCounts> {
    const name = "get_all_entities_counts";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return allEntitiesCountsSchema.parse(await invoker<unknown>(name));
  }

  async markEntryRead(signal: AbortSignal, id: string): Promise<Entry> {
    const invoker = decorate(documentSave("entry", id))
      .with(abortable, { signal })
      .with(logged, { logger, name: "mark_entry_read" });

    const result = await invoker<unknown>("mark_entry_read", { id });
    return EntrySchema.parse(result);
  }

  async markEntriesRead(
    signal: AbortSignal,
    ids: string[]
  ): ReturnType<Platform["markEntriesRead"]> {
    const name = "mark_entries_read";
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name });

    return entryFailures(name, await invoker<unknown>(name, { ids }));
  }

  async markEntryUnread(signal: AbortSignal, id: string): Promise<Entry> {
    const invoker = decorate(documentSave("entry", id))
      .with(abortable, { signal })
      .with(logged, { logger, name: "mark_entry_unread" });

    const result = await invoker<unknown>("mark_entry_unread", { id });
    return EntrySchema.parse(result);
  }

  // Articles ------------------------------------------------------------------

  async createArticleDiagnostic(mode: string): Promise<string> {
    const name = "create_article_diagnostic";
    const invoker = decorate(invoke).with(logged, { logger, name });

    const result = await invoker<unknown>(name, { mode });
    return DiagnosticIdSchema.parse(result);
  }

  addArticleDiagnosticEvent(
    id: string,
    step: ArticleDiagnosticStep,
    outcome: ArticleDiagnosticOutcome,
    code: string
  ): Promise<void> {
    const name = "add_article_diagnostic_event";
    const invoker = decorate(invoke).with(logged, { logger, name });

    return invoker<void>(name, { id, step, outcome, code });
  }

  async getArticleDiagnostic(id: string): Promise<ArticleDiagnostic | null> {
    const name = "get_article_diagnostic";
    const invoker = decorate(invoke).with(logged, { logger, name });

    const result = await invoker<unknown>(name, { id });
    return articleDiagnosticSchema.nullable().parse(result);
  }

  async openStoredPdf(url: string, entryId?: string): Promise<void> {
    await invoke("open_stored_pdf", { url, entryId });
  }

  async readStoredPdf(
    signal: AbortSignal,
    url: string
  ): Promise<{ pdfBase64?: string | null; pdfEntryId?: string } | null> {
    const result = await decorate(invoke).with(abortable, { signal })(
      "read_stored_pdf",
      { url }
    );
    return loadArticleResultSchema.nullable().parse(result);
  }

  readStoredPdfById: Platform["readStoredPdfById"] = async (signal, id) => {
    const result = await decorate(invoke).with(abortable, { signal })(
      "read_stored_pdf_by_id",
      { id }
    );
    return loadArticleResultSchema.nullable().parse(result);
  };

  async loadArticle(
    signal: AbortSignal,
    url: string,
    keepOpen?: boolean,
    diagnosticId?: string
  ): Promise<ArticleLoadResult> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "load_article" });

    const cancel = () => {
      if (diagnosticId)
        void invoke("cancel_article_load", { diagnosticId }).catch(() => {});
    };
    signal.throwIfAborted();
    signal.addEventListener("abort", cancel, { once: true });
    try {
      const result = await invoker("load_article", {
        url,
        keepOpen: keepOpen ?? false,
        diagnosticId,
      });
      return loadArticleResultSchema.parse(result);
    } finally {
      signal.removeEventListener("abort", cancel);
    }
  }

  async findArticle(
    signal: AbortSignal,
    url: string,
    diagnosticId?: string
  ): Promise<Article | null> {
    const abortableInvoke = decorate(invoke).with(abortable, { signal });
    const invoker =
      diagnosticId === ""
        ? abortableInvoke
        : abortableInvoke.with(logged, { logger, name: "find_article" });
    const result = await invoker<unknown | null>("find_article", {
      diagnosticId: diagnosticId || undefined,
      url,
    });
    if (result === null || result === undefined) return null;
    return ArticleSchema.parse(result);
  }

  async saveArticle(
    signal: AbortSignal,
    article: Article,
    imageData: Record<string, string> = {},
    diagnosticId?: string,
    faviconCandidates: string[] = []
  ): Promise<Article> {
    const invoker = decorate(documentSave("entry", article.id))
      .with(abortable, { signal })
      .with(logged, { logger, name: "save_article" });

    const result = await invoker<unknown>("save_article", {
      diagnosticId,
      id: article.id,
      url: article.url,
      title: article.title,
      publishedAt: article.publishedAt,
      updatedAt: article.updatedAt,
      summary: article.summary,
      favicon: article.favicon,
      markdown: article.content,
      imageData,
      faviconCandidates,
    });

    return ArticleSchema.parse(result);
  }

  async listFavoriteEntries(signal: AbortSignal): Promise<Entry[]> {
    const result = await decorate(invoke).with(abortable, { signal })<unknown>(
      "list_favorite_entries"
    );
    return EntriesSchema.parse(result);
  }

  async listImportedEntries(
    signal: AbortSignal,
    filter: CollectionFilter
  ): Promise<ImportedEntry[]> {
    const result = await decorate(nativeInvoke).with(abortable, { signal })(
      "list_imported_entries",
      { entityFilter: filter }
    );
    return ImportedEntriesSchema.parse(result);
  }

  async clearImported(ids: string[]): ReturnType<Platform["clearImported"]> {
    const name = "clear_imported";
    return entryFailures(name, await invoke<unknown>(name, { ids }));
  }

  async listTrashedEntries(signal: AbortSignal): Promise<Entry[]> {
    const result = await decorate(invoke).with(abortable, { signal })<unknown>(
      "list_trashed_entries"
    );
    return EntriesSchema.parse(result);
  }

  async setArticleTrashed(id: string, trashed: boolean): Promise<Article> {
    const result = await invoke("set_article_trashed", { id, trashed });
    return ArticleSchema.parse(result);
  }

  async emptyTrash(ids: string[]): Promise<string[]> {
    return z.array(z.string()).parse(await invoke("empty_trash", { ids }));
  }

  async readArticleScope(signal: AbortSignal, id: string): Promise<Article> {
    const result = await decorate(invoke).with(abortable, { signal })<unknown>(
      "read_article_scope",
      { id }
    );
    return ArticleSchema.parse(result);
  }

  async readArticleAuthors(signal: AbortSignal, id: string): Promise<string[]> {
    const result = await decorate(invoke).with(abortable, { signal })<unknown>(
      "read_article_authors",
      { id }
    );
    return z.array(z.string()).parse(result).map(sanitizeText);
  }

  async readEntry(signal: AbortSignal, id: string): Promise<Entry> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "read_entry" });

    const result = await invoker<unknown>("read_entry", { id });
    return EntrySchema.parse(result);
  }

  async readArticle(
    signal: AbortSignal,
    id: string,
    diagnosticId?: string
  ): Promise<Article> {
    const invoker = decorate(documentSave("entry", id))
      .with(abortable, { signal })
      .with(logged, { logger, name: "read_article" });

    const result = await invoker<unknown>("read_article", { diagnosticId, id });
    return ArticleSchema.parse(result);
  }

  async recoverEntryImages(
    signal: AbortSignal,
    id: string,
    recovery: ImageRecovery,
    diagnosticId?: string
  ): Promise<Article> {
    const invoker = decorate(documentSave("entry", id)).with(abortable, {
      signal,
    });
    const cancel = () => {
      if (diagnosticId)
        void invoke("cancel_article_load", { diagnosticId }).catch(() => {});
    };
    signal.throwIfAborted();
    signal.addEventListener("abort", cancel, { once: true });
    try {
      const result = await invoker<unknown>("recover_entry_images", {
        id,
        recovery,
        diagnosticId,
      });
      return ArticleSchema.parse(result);
    } finally {
      signal.removeEventListener("abort", cancel);
    }
  }

  async readEntryImages(
    signal: AbortSignal,
    id: string,
    refs: string[]
  ): Promise<(string | null)[]> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "read_entry_images" });

    const result = await invoker<(string | null)[]>("read_entry_images", {
      id,
      refs,
    });
    return ReadEntryImagesSchema.parse(result);
  }

  // `__kind` is minted on the way back by ArticleSchema
  // below, so it's omitted from the input. Tactical fix — see TECH_DEBT.md
  // "Frontend type branding (`__kind`)".
  async createArticle(
    signal: AbortSignal,
    article: Omit<Article, "id" | "createdAt" | "__kind" | "isFavorite">,
    imageData: Record<string, string> = {},
    diagnosticId?: string,
    faviconCandidates: string[] = []
  ): Promise<Article> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "create_article" });

    const result = await invoker<unknown>("create_article", {
      diagnosticId,
      url: article.url,
      title: article.title,
      publishedAt: article.publishedAt,
      updatedAt: article.updatedAt,
      summary: article.summary,
      favicon: article.favicon,
      markdown: article.content,
      imageData,
      faviconCandidates,
    });

    return ArticleSchema.parse(result);
  }

  // Annotations ---------------------------------------------------------------

  async addAnnotation(
    signal: AbortSignal,
    annotation: Omit<Annotation, "createdAt" | "updatedAt" | "__kind">
  ): Promise<Article> {
    const invoker = decorate(documentSave("entry", annotation.reference))
      .with(abortable, { signal })
      .with(logged, { logger, name: "add_annotation" });

    const result = await invoker<unknown>("add_annotation", {
      articleId: annotation.reference,
      id: annotation.id,
      text: annotation.text.map(sanitizeUserText),
      occurrence: annotation.occurrence,
      color: annotation.color,
      comment: sanitizeOptional(annotation.comment),
    });

    return ArticleSchema.parse(result);
  }

  async replaceAnnotation(
    signal: AbortSignal,
    oldId: string,
    annotation: Omit<Annotation, "createdAt" | "updatedAt" | "__kind">,
    preserveComment = false
  ): Promise<Article> {
    const invoker = decorate(documentSave("entry", annotation.reference))
      .with(abortable, { signal })
      .with(logged, { logger, name: "replace_annotation" });

    const result = await invoker<unknown>("replace_annotation", {
      articleId: annotation.reference,
      oldId,
      id: annotation.id,
      text: annotation.text.map(sanitizeUserText),
      occurrence: annotation.occurrence,
      color: annotation.color,
      comment: sanitizeOptional(annotation.comment),
      ...(preserveComment && { preserveComment }),
    });

    return ArticleSchema.parse(result);
  }

  async setArticleComment(
    id: string,
    annotationId: string | undefined,
    comment: string | null
  ): Promise<Article> {
    const result = await documentSave("entry", id)("set_article_comment", {
      id,
      annotationId,
      comment: sanitizeOptional(comment),
    });
    return ArticleSchema.parse(result);
  }

  async deleteAnnotation(
    signal: AbortSignal,
    annotation: Pick<Annotation, "id" | "reference">
  ): Promise<Article> {
    const invoker = decorate(documentSave("entry", annotation.reference))
      .with(abortable, { signal })
      .with(logged, { logger, name: "delete_annotation" });

    const result = await invoker<unknown>("delete_annotation", {
      articleId: annotation.reference,
      annotationId: annotation.id,
    });
    return ArticleSchema.parse(result);
  }

  // Topics --------------------------------------------------------------------

  async createTopic(
    signal: AbortSignal,
    topic: CreateTopicInput
  ): Promise<Topic> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "create_topic" });

    const result = await invoker<unknown>("create_topic", {
      title: sanitizeUserText(topic.title),
      summary: sanitizeOptional(topic.summary),
      threshold: topic.threshold ?? null,
    });
    return TopicSchema.parse(result);
  }

  async saveTopic(signal: AbortSignal, topic: Topic): Promise<Topic> {
    const invoker = decorate(documentSave("topic", topic.id))
      .with(abortable, { signal })
      .with(logged, { logger, name: "save_topic" });

    const result = await invoker<unknown>("save_topic", {
      id: topic.id,
      title: sanitizeUserText(topic.title),
      summary: sanitizeOptional(topic.summary),
      threshold: topic.threshold ?? null,
    });

    return TopicSchema.parse(result);
  }

  async deleteTopic(
    signal: AbortSignal,
    id: string,
    smartFolderIds: string[]
  ): Promise<void> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "delete_topic" });

    await invoker<void>("delete_topic", { id, smartFolderIds });
  }

  async listTopics(signal: AbortSignal): Promise<Topic[]> {
    const name = "list_topics";
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name });

    const results = await invoker<unknown[]>(name);

    return parseNativeItems(name, TopicSchema, results);
  }

  async readTopic(signal: AbortSignal, id: string): Promise<Topic> {
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name: "read_topic" });

    const result = await invoker<unknown>("read_topic", { id });
    return TopicSchema.parse(result);
  }

  async listSimilarTopics(signal: AbortSignal, id: string) {
    const name = "list_similar_topics";
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name });
    const result = await invoker<unknown>(name, { id });
    return SimilarTopicsSchema.parse(result);
  }

  async listTopicEntities(
    signal: AbortSignal,
    id: string,
    filter: Filter,
    sort: TopicSort = "similarity"
  ): Promise<ListEntity[]> {
    const name = "list_topic_entities";
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name });
    const results = await invoker<unknown[]>(name, {
      id,
      entityFilter: filter,
      sort,
    });
    return parseNativeItems(name, ListEntitySchema, results);
  }

  // Bookmarks -----------------------------------------------------------------

  async addBookmark(
    signal: AbortSignal,
    id: string,
    color: string
  ): Promise<{ entry: Entry; indexUpdated: boolean }> {
    const invoker = decorate(documentSave("entry", id))
      .with(abortable, { signal })
      .with(logged, { logger, name: "add_bookmark" });

    const result = await invoker<unknown>("add_bookmark", { id, color });
    return BookmarkResultSchema.parse(result);
  }

  async deleteBookmark(
    signal: AbortSignal,
    id: string
  ): Promise<{ entry: Entry; indexUpdated: boolean }> {
    const invoker = decorate(documentSave("entry", id))
      .with(abortable, { signal })
      .with(logged, { logger, name: "delete_bookmark" });

    const result = await invoker<unknown>("delete_bookmark", { id });
    return BookmarkResultSchema.parse(result);
  }

  // Embedding queries ---------------------------------------------------------

  async queryByEntity(
    signal: AbortSignal,
    id: string,
    entityFilter: Filter = "all",
    minSimilarity: number | null = null,
    maxSimilarity: number | null = null,
    limit: number | null = null
  ): Promise<Ranked<ManagedEntity>[]> {
    const name = "search_by_entity";
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name });

    const results = await invoker<unknown[]>(name, {
      id,
      limit,
      minSimilarity,
      maxSimilarity,
      entityFilter,
    });

    return parseNativeItems(name, EmbeddedEntitySchema, results);
  }

  async queryByText(
    signal: AbortSignal,
    text: string,
    entityFilter?: Filter,
    minSimilarity?: number | null,
    maxSimilarity?: number | null,
    limit?: number | null
  ): Promise<Ranked<ManagedEntity>[]> {
    const name = "search_by_text";
    const invoker = decorate(invoke)
      .with(abortable, { signal })
      .with(logged, { logger, name });

    const results = await invoker<unknown[]>(name, {
      text,
      limit,
      minSimilarity,
      maxSimilarity,
      entityFilter,
    });

    return parseNativeItems(name, EmbeddedEntitySchema, results);
  }

  async searchSimilarTopics(
    signal: AbortSignal,
    title: string,
    summary: string
  ): Promise<Topic[]> {
    const invokeSearch = decorate(invoke).with(abortable, { signal });
    const results = await invokeSearch<unknown[]>("search_similar_topics", {
      title,
      summary,
    });
    return results.map((result) => TopicSchema.parse(result));
  }

  // Events --------------------------------------------------------------------

  onOpenLibrary(callback: () => void): Promise<UnlistenFn> {
    const name: AppEvent = "menu:open-library";
    const listener = decorate(callback).with(logged, { logger, name });
    return listen(name, listener);
  }

  onFeedsImported(
    callback: (outcome: ImportOutcome<Feed>) => void
  ): Promise<UnlistenFn> {
    return listenPayload("feeds:imported", FeedImportOutcomeSchema, callback);
  }

  onFeedsExported(
    callback: (outcome: ExportOutcome) => void
  ): Promise<UnlistenFn> {
    return listenPayload("feeds:exported", exportOutcomeSchema, callback);
  }

  onBookmarksImported(
    callback: (outcome: BookmarkImportOutcome) => void
  ): Promise<UnlistenFn> {
    return listenPayload(
      "bookmarks:imported",
      bookmarkImportOutcomeSchema,
      callback
    );
  }

  onBookmarksExported(
    callback: (outcome: ExportOutcome) => void
  ): Promise<UnlistenFn> {
    return listenPayload("bookmarks:exported", exportOutcomeSchema, callback);
  }

  onFeedRefreshed(callback: (feed: Feed) => void): Promise<UnlistenFn> {
    return listenPayload("feed:refreshed", FeedSchema, callback);
  }

  onFeedsRefreshed(callback: () => void): Promise<UnlistenFn> {
    const name: DomainEvent = "feeds:refreshed";
    const listener = decorate(() => callback()).with(logged, { logger, name });
    return listen(name, listener);
  }

  onLibraryModeChanged(
    callback: (isLibraryReadOnly: boolean) => void
  ): Promise<UnlistenFn> {
    const name: DomainEvent = "library:mode-changed";
    const listener = decorate((e: { payload: unknown }) => {
      if (typeof e.payload === "boolean") callback(e.payload);
    }).with(logged, { logger, name });
    return listen<unknown>(name, listener);
  }

  onUnreadChanged(callback: (entries: Entry[]) => void): Promise<UnlistenFn> {
    return listenPayload("unread:changed", EntriesSchema, callback);
  }

  onBookmarkChanged(callback: (entry: Entry) => void): Promise<UnlistenFn> {
    return listenPayload("bookmark:changed", EntrySchema, callback);
  }

  onAnnotationChanged(
    callback: (entity: ListEntity) => void
  ): Promise<UnlistenFn> {
    return listenPayload("annotation:changed", ListEntitySchema, callback);
  }

  onAnnotationReplaced(
    callback: (replacement: { oldId: string; entity: ListEntity }) => void
  ): Promise<UnlistenFn> {
    return listenPayload(
      "annotation:replaced",
      AnnotationReplacementSchema,
      callback
    );
  }

  onAnnotationDeleted(callback: (id: string) => void): Promise<UnlistenFn> {
    const name: DomainEvent = "annotation:deleted";
    const listener = decorate((e: { payload: string }) =>
      callback(e.payload)
    ).with(logged, { logger, name });
    return listen<string>(name, listener);
  }

  onFaviconChanged(callback: (article: Article) => void): Promise<UnlistenFn> {
    return listenPayload("favicon:changed", ArticleSchema, callback);
  }

  onEmbeddingsChanged(callback: () => void): Promise<UnlistenFn> {
    const name: DomainEvent = "embedding:changed";
    const listener = decorate(callback).with(logged, { logger, name });
    return listen(name, listener);
  }

  async getTheme(): Promise<string> {
    const name = "get_theme";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<string>(name);
  }

  async getSystemAccent(): Promise<string | null> {
    const name = "get_system_accent";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<string | null>(name);
  }

  async setTheme(theme: string): Promise<void> {
    const name = "set_theme";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { theme });
  }

  async getFetchSettings(): Promise<FetchSettings> {
    const name = "get_fetch_settings";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return fetchSettingsSchema.parse(await invoker(name));
  }

  async setFetchSetting(change: FetchSettingChange): Promise<void> {
    const name = "set_fetch_setting";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { change });
  }

  async getImportMaxBytes(): Promise<number> {
    const name = "get_import_max_bytes";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<number>(name);
  }

  async setImportMaxBytes(value: number): Promise<void> {
    const name = "set_import_max_bytes";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { value });
  }

  async getRefreshOnStartup(): Promise<boolean> {
    const name = "get_refresh_on_startup";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<boolean>(name);
  }

  async setRefreshOnStartup(value: boolean): Promise<void> {
    const name = "set_refresh_on_startup";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { value });
  }

  async getHtmlReaderPrefs(): Promise<{
    fontFamily: string;
    fontSize: number;
    lineHeight: number;
  }> {
    const name = "get_html_reader_prefs";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return htmlReaderPrefsSchema.parse(await invoker(name));
  }

  async setHtmlReaderFontFamily(value: string): Promise<void> {
    const name = "set_html_reader_font_family";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { value });
  }

  async setHtmlReaderFontSize(value: number): Promise<void> {
    const name = "set_html_reader_font_size";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { value });
  }

  async setHtmlReaderLineHeight(value: number): Promise<void> {
    const name = "set_html_reader_line_height";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { value });
  }

  async setCollectionFilterMenu(value: CollectionFilter): Promise<void> {
    return invoke("set_collection_filter_menu", { value });
  }
  onCollectionFilterSelected(
    callback: (value: CollectionFilter) => void
  ): Promise<UnlistenFn> {
    return listenPayload(
      "menu:collection-filter",
      collectionFilterSchema,
      callback
    );
  }

  async getShowSidebar(): Promise<boolean> {
    const name = "get_show_sidebar";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<boolean>(name);
  }

  async setShowSidebar(value: boolean): Promise<void> {
    const name = "set_show_sidebar";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { value });
  }

  async getShowInspector(): Promise<boolean> {
    const name = "get_show_inspector";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<boolean>(name);
  }

  async setShowInspector(value: boolean): Promise<void> {
    const name = "set_show_inspector";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { value });
  }

  async getXagaColors(): Promise<boolean> {
    const name = "get_xaga_colors";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<boolean>(name);
  }

  async setXagaColors(value: boolean): Promise<void> {
    const name = "set_xaga_colors";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { value });
  }

  onSetTheme(callback: (theme: string) => void): Promise<UnlistenFn> {
    const name: AppEvent = "menu:set-theme";
    const listener = decorate((e: { payload: string }) =>
      callback(e.payload)
    ).with(logged, { logger, name });
    return listen<string>(name, listener);
  }

  getHtmlReaderView(): Promise<string> {
    return decorate(invoke).with(logged, {
      logger,
      name: "get_html_reader_view",
    })<string>("get_html_reader_view");
  }

  setHtmlReaderView(view: HtmlReaderView): Promise<void> {
    return decorate(invoke).with(logged, {
      logger,
      name: "set_html_reader_view",
    })<void>("set_html_reader_view", { value: view });
  }

  onHtmlReaderView(
    callback: (view: HtmlReaderView) => void
  ): Promise<UnlistenFn> {
    const name: AppEvent = "menu:html-reader-view";
    const listener = decorate(callback).with(logged, { logger, name });
    return listen(name, (e) => listener(e.payload as HtmlReaderView));
  }

  onHtmlReaderViewChangedFromSettings(
    callback: (view: HtmlReaderView) => void
  ): Promise<UnlistenFn> {
    const name: AppEvent = "settings:html-reader-view";
    const listener = decorate(callback).with(logged, { logger, name });
    return listen(name, (e) => listener(e.payload as HtmlReaderView));
  }

  onShowSidebar(callback: (show: boolean) => void): Promise<UnlistenFn> {
    const name: AppEvent = "menu:show-sidebar";
    const listener = decorate((e: { payload: boolean }) =>
      callback(e.payload)
    ).with(logged, { logger, name });
    return listen<boolean>(name, listener);
  }

  onLoaderClosed(callback: (data: LoaderClosed) => void): Promise<UnlistenFn> {
    return listenPayload("loader:closed", loaderClosedSchema, callback, {
      target: "main",
    });
  }

  onFind(callback: () => void): Promise<UnlistenFn> {
    const name: AppEvent = "menu:find";
    const listener = decorate(callback).with(logged, { logger, name });
    return listen(name, listener);
  }

  onHistoryNavigate(
    callback: (direction: HistoryDirection) => void
  ): Promise<UnlistenFn> {
    const name: AppEvent = "menu:history-navigate";
    return listen<HistoryDirection>(name, (event) => callback(event.payload));
  }

  setHistoryNavigation(
    availability: HistoryNavigationAvailability
  ): Promise<void> {
    const name = "set_history_navigation";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, {
      canGoBack: availability.canGoBack,
      canGoForward: availability.canGoForward,
    });
  }

  onClearHistory(callback: () => void): Promise<UnlistenFn> {
    const name: AppEvent = "menu:clear-history";
    const listener = decorate(callback).with(logged, { logger, name });
    return listen(name, listener);
  }

  setFavoritesMenu(items: FavoriteMenuItem[]): Promise<void> {
    return invoke("set_favorites_menu", { items });
  }

  onFavoriteMenuSelected(callback: (key: string) => void): Promise<UnlistenFn> {
    const name: AppEvent = "menu:favorite";
    return listen<string>(name, (event) => callback(event.payload));
  }

  clearWebviewHistory(): Promise<void> {
    const name = "clear_webview_history";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name);
  }

  async readAnnotationTags(
    signal: AbortSignal,
    entryId: string,
    annotationId: string
  ): Promise<string[]> {
    const result = await invoke("read_annotation_tags", {
      entryId,
      annotationId,
    });
    signal.throwIfAborted();
    return TagIdsSchema.parse(result);
  }

  async setAnnotationTag(
    entryId: string,
    annotationId: string,
    tagId: string,
    assigned: boolean
  ): Promise<AnnotationTagChange> {
    return annotationTagChangeSchema.parse(
      await documentSave("entry", entryId)("set_annotation_tag", {
        entryId,
        annotationId,
        tagId,
        assigned,
      })
    );
  }

  onAnnotationTagsChanged(
    callback: (change: AnnotationTagChange) => void
  ): Promise<UnlistenFn> {
    return listen<unknown>(
      "annotation-tags:changed" satisfies DomainEvent,
      (event) => callback(annotationTagChangeSchema.parse(event.payload))
    );
  }

  async readEntryTags(signal: AbortSignal, id: string): Promise<string[]> {
    const result = await invoke("read_entry_tags", { id });
    signal.throwIfAborted();
    return TagIdsSchema.parse(result);
  }

  async setEntryTag(
    id: string,
    tagId: string,
    assigned: boolean
  ): Promise<EntryTagChange> {
    return entryTagChangeSchema.parse(
      await documentSave("entry", id)("set_entry_tag", { id, tagId, assigned })
    );
  }

  onEntryTagsChanged(
    callback: (change: EntryTagChange) => void
  ): Promise<UnlistenFn> {
    return listen<unknown>(
      "entry-tags:changed" satisfies DomainEvent,
      (event) => callback(entryTagChangeSchema.parse(event.payload))
    );
  }

  async listTagEntities(
    signal: AbortSignal,
    tagIds: string[],
    filter: Filter = "unread"
  ): Promise<ListEntity[]> {
    const result = await invoke("list_tag_entities", {
      tagIds,
      entityFilter: filter,
    });
    signal.throwIfAborted();
    return ListEntitiesSchema.parse(result);
  }

  async countTagUnread(signal: AbortSignal, tagIds: string[]): Promise<number> {
    const result = await invoke("count_tag_unread", { tagIds });
    signal.throwIfAborted();
    return CountSchema.parse(result);
  }

  async countTags(signal: AbortSignal) {
    const result = await invoke("count_tags");
    signal.throwIfAborted();
    return TagCountsSchema.parse(result);
  }

  async readTagStatus(signal: AbortSignal): Promise<TagSnapshot> {
    const result = await invoke("read_tag_status");
    signal.throwIfAborted();
    return TagSnapshotSchema.parse(result);
  }

  async renameTag(id: string, name: string): Promise<TagSnapshot> {
    return TagSnapshotSchema.parse(
      await invoke("rename_tag", { id, name: sanitizeUserText(name) })
    );
  }

  async deleteTag(id: string, smartFolderIds: string[]): Promise<TagSnapshot> {
    return TagSnapshotSchema.parse(
      await invoke("delete_tag", { id, smartFolderIds })
    );
  }

  async mergeTags(
    sourceId: string,
    destinationId: string,
    losingId: string,
    smartFolderIds: string[]
  ): Promise<TagSnapshot> {
    return TagSnapshotSchema.parse(
      await invoke("merge_tags", {
        sourceId,
        destinationId,
        losingId,
        smartFolderIds,
      })
    );
  }

  previewTagMerge(sourceId: string, destinationId: string): Promise<string> {
    return invoke("preview_tag_merge", { sourceId, destinationId });
  }

  async listSmartFolders(signal: AbortSignal): Promise<SmartFolder[]> {
    const result = await invoke("list_smart_folders");
    signal.throwIfAborted();
    return SmartFoldersSchema.parse(result);
  }

  async listSmartFoldersReferencing(reference: {
    topicId?: string;
    tagId?: string;
  }): Promise<SmartFolder[]> {
    return SmartFoldersSchema.parse(
      await invoke("list_smart_folders_referencing", reference)
    );
  }

  editSmartFolder(edit: SmartFolderEdit): Promise<void> {
    if (edit.action === "delete") return invoke("edit_smart_folder", { edit });
    const name = sanitizeUserText(edit.folder.name);
    return invoke("edit_smart_folder", {
      edit: { ...edit, folder: { ...edit.folder, name } },
    });
  }

  async evaluateSmartFolder(
    signal: AbortSignal,
    id: string,
    includeEntities: boolean
  ): Promise<SmartFolderEvaluation> {
    const result = await invoke("evaluate_smart_folder", {
      id,
      includeEntities,
    });
    signal.throwIfAborted();
    return SmartFolderEvaluationSchema.parse(result);
  }

  onSmartFoldersChanged(callback: () => void): Promise<UnlistenFn> {
    return listen("smart-folders:changed" satisfies DomainEvent, () =>
      callback()
    );
  }

  onTagsChanged(
    callback: (snapshot: TagSnapshot) => void
  ): Promise<UnlistenFn> {
    return listen<unknown>("tags:changed" satisfies DomainEvent, (event) =>
      callback(TagSnapshotSchema.parse(event.payload))
    );
  }

  async createTag(name: string): Promise<Tag> {
    return TagSchema.parse(
      await invoke("create_tag", { name: sanitizeUserText(name) })
    );
  }

  async exportTaggedArticles(tagId: string): Promise<void> {
    await invoke("export_tagged_articles", { id: tagId });
  }

  onTagCreated(callback: (tag: Tag) => void): Promise<UnlistenFn> {
    const name: DomainEvent = "tag:created";
    return listen<unknown>(name, (event) =>
      callback(TagSchema.parse(event.payload))
    );
  }

  async listFavorites(signal: AbortSignal): Promise<FavoriteNode[]> {
    const result = await invoke("list_favorites");
    signal.throwIfAborted();
    return FavoritesSchema.parse(result).favorites;
  }

  async countFolders(signal: AbortSignal, asOf: string) {
    const result = await invoke("count_folders", { asOf });
    signal.throwIfAborted();
    return FolderCountsSchema.parse(result);
  }

  async listFolderEntities(
    signal: AbortSignal,
    id: string,
    filter: Filter,
    asOf: string
  ): Promise<ListEntity[]> {
    const result = await invoke("list_folder_entities", {
      id,
      entityFilter: filter,
      asOf,
    });
    signal.throwIfAborted();
    return ListEntitiesSchema.parse(result);
  }

  organizeFavorites(edit: FavoriteEdit): Promise<void> {
    if (edit.action !== "createGroup" && edit.action !== "renameGroup")
      return invoke("organize_favorites", { edit });
    return invoke("organize_favorites", {
      edit: { ...edit, title: sanitizeUserText(edit.title) },
    });
  }

  setFavorite(
    target: FavoriteTarget,
    favorited: boolean,
    placement?: import("../favorites").FavoritePlacement
  ): Promise<void> {
    return invoke("set_favorite", {
      target,
      favorited,
      ...(placement && { placement }),
    });
  }

  async onFavoriteChanged(
    callback: (change: FavoriteChange) => void
  ): Promise<UnlistenFn> {
    const stop = await listenPayload(
      "favorite:changed",
      favoriteStatusChangeSchema,
      callback
    );
    try {
      const organized = await listenPayload(
        "favorites:organized",
        favoriteEditSchema,
        (edit) => callback({ edit })
      );
      return () => {
        stop();
        organized();
      };
    } catch (error) {
      stop();
      throw error;
    }
  }

  getPublisherJavascriptAllowed(): Promise<boolean> {
    return invoke<boolean>("get_publisher_javascript_allowed");
  }

  setPublisherJavascriptAllowed(value: boolean): Promise<void> {
    return invoke<void>("set_publisher_javascript_allowed", { value });
  }

  getIndexedDbAllowed(): Promise<boolean> {
    return invoke<boolean>("get_indexed_db_allowed");
  }

  setIndexedDbAllowed(value: boolean): Promise<void> {
    return invoke<void>("set_indexed_db_allowed", { value });
  }

  async getPersistMainWindowView(): Promise<boolean> {
    return invoke<boolean>("get_persist_main_window_view");
  }

  async setPersistMainWindowView(value: boolean): Promise<void> {
    return invoke<void>("set_persist_main_window_view", { value });
  }

  getEasyPrivacyEnabled(): Promise<boolean> {
    return invoke<boolean>("get_easyprivacy_enabled");
  }

  setEasyPrivacyEnabled(value: boolean): Promise<void> {
    return invoke<void>("set_easyprivacy_enabled", { value });
  }

  getRemoteImagesAllowed(): Promise<boolean> {
    return invoke<boolean>("get_remote_images_allowed");
  }

  setRemoteImagesAllowed(value: boolean): Promise<void> {
    return invoke<void>("set_remote_images_allowed", { value });
  }

  setLoadRemoteImage(value: boolean): Promise<void> {
    return invoke<void>("set_load_remote_image", { value });
  }

  getLoadRemoteImage(): Promise<boolean> {
    return invoke<boolean>("get_load_remote_image");
  }

  getInlinePdfReader(): Promise<boolean> {
    return decorate(invoke).with(logged, {
      logger,
      name: "get_inline_pdf_reader",
    })<boolean>("get_inline_pdf_reader");
  }

  setInlinePdfReader(value: boolean): Promise<void> {
    return decorate(invoke).with(logged, {
      logger,
      name: "set_inline_pdf_reader",
    })<void>("set_inline_pdf_reader", { value });
  }

  onInlinePdfReaderChanged(
    callback: (value: boolean) => void
  ): Promise<UnlistenFn> {
    const name: AppEvent = "settings:inline-pdf-reader";
    const listener = decorate(callback).with(logged, { logger, name });
    return listen(name, (e) => listener(e.payload as boolean));
  }

  getAllowedDomains(): Promise<string[]> {
    const name = "get_allowed_domains";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<string[]>(name);
  }

  setAllowedDomains(domains: string[]): Promise<void> {
    const name = "set_allowed_domains";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { domains });
  }

  setFindEnabled(enabled: boolean): Promise<void> {
    const name = "set_find_enabled";
    const invoker = decorate(invoke).with(logged, { logger, name });
    return invoker<void>(name, { enabled });
  }

  onLibrarySwitching(callback: (active: boolean) => void): Promise<UnlistenFn> {
    const name: AppEvent = "library:switching";
    return listen<boolean>(name, (event) => callback(event.payload));
  }

  onShutdown(callback: () => void): Promise<UnlistenFn> {
    const name: DomainEvent = "embedding:shutdown";
    const listener = decorate(callback).with(logged, { logger, name });
    return listen(name, listener);
  }

  onThemeChangedFromSettings(
    callback: (theme: string) => void
  ): Promise<UnlistenFn> {
    const name: AppEvent = "settings:theme";
    const listener = decorate((e: { payload: string }) =>
      callback(e.payload)
    ).with(logged, { logger, name });
    return listen<string>(name, listener);
  }

  onXagaColorsChanged(callback: (value: boolean) => void): Promise<UnlistenFn> {
    const name: AppEvent = "settings:xaga-colors";
    const listener = decorate((e: { payload: boolean }) =>
      callback(e.payload)
    ).with(logged, { logger, name });
    return listen<boolean>(name, listener);
  }

  onHtmlReaderFontFamilyChanged(
    callback: (value: string) => void
  ): Promise<UnlistenFn> {
    const name: AppEvent = "settings:html-reader-font-family";
    const listener = decorate((e: { payload: string }) =>
      callback(e.payload)
    ).with(logged, { logger, name });
    return listen<string>(name, listener);
  }

  onHtmlReaderFontSizeChanged(
    callback: (value: number) => void
  ): Promise<UnlistenFn> {
    const name: AppEvent = "settings:html-reader-font-size";
    const listener = decorate((e: { payload: number }) =>
      callback(e.payload)
    ).with(logged, { logger, name });
    return listen<number>(name, listener);
  }

  onHtmlReaderLineHeightChanged(
    callback: (value: number) => void
  ): Promise<UnlistenFn> {
    const name: AppEvent = "settings:html-reader-line-height";
    const listener = decorate((e: { payload: number }) =>
      callback(e.payload)
    ).with(logged, { logger, name });
    return listen<number>(name, listener);
  }

  onRefreshOnStartupChanged(
    callback: (value: boolean) => void
  ): Promise<UnlistenFn> {
    const name: AppEvent = "settings:refresh-on-startup";
    const listener = decorate((e: { payload: boolean }) =>
      callback(e.payload)
    ).with(logged, { logger, name });
    return listen<boolean>(name, listener);
  }
}
