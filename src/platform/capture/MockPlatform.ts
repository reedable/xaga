import {
  saveStartupView,
  summarizeStartupRow,
} from "../../components/list/startupViewSnapshot";
import { historyPeriodFromId, historyPeriodId } from "../../readingHistory";
import { getEntityDate } from "../../utils/formatDate";
import type { LibraryFilter } from "../../libraryFilter";
import { emitDocumentConflict } from "../../events/documentConflict";
import type { FetchSettings } from "../fetchSettings";
import type { CollectionFilter } from "../../collectionFilter";
import type { IndexStatus, Platform, RebuildState } from "../Platform";
import type {
  Annotation,
  Entry,
  Filter,
  HtmlReaderView,
  ListEntity,
  Topic,
} from "../../types";
import {
  favoriteFolders,
  favoriteKey,
  favoriteTargets,
  type FavoriteNode,
  type FavoriteNodeRef,
} from "../../favorites";
import {
  createFeedDescription,
  createFixtures,
  createReaderOverflowFixtures,
  createSidebarHeightFixtures,
  createStickyFavoriteFixtures,
  captureDate,
  capturePdf,
  capturePdfBase64,
  captureLegacyPdfUrl,
  additionalFeedUrl,
  captureImages,
} from "./fixtures";
import { EMPTY_CRITERIA, type SmartFolder } from "../../smartFolders";
import { tagNameComparison } from "../../utils/tags";

type EventName = {
  [K in keyof Platform]: K extends `on${string}` ? K : never;
}[keyof Platform];
type EventValue<K extends EventName> = Parameters<
  Parameters<Platform[K]>[0]
>[0];

/** A recorded visit to an article. */
type HistoryVisit = {
  entryId: string;
  visitedAt: string;
  articleView: HtmlReaderView | null;
};

export class MockPlatform implements Platform {
  private errorConsole: import("../../errorConsole").ErrorConsoleSnapshot = {
    groups: [],
    selectedId: null,
    revision: 0,
  };
  async retainErrorNotification(
    notification: import("../../errorConsole").ErrorNotification
  ) {
    const existing = this.errorConsole.groups.find(
      (g) =>
        g.code === notification.code &&
        g.operation === notification.operation &&
        g.target === notification.target &&
        ((g.operation !== null && g.target !== null) ||
          g.message === notification.message)
    );
    const now = Date.now();
    const group = {
      ...notification,
      id: existing?.id ?? String(++this.errorConsole.revision),
      count: (existing?.count ?? 0) + 1,
      firstAt: existing?.firstAt ?? now,
      lastAt: now,
      truncated: false,
    };
    this.errorConsole.groups = [
      ...this.errorConsole.groups.filter((g) => g.id !== group.id),
      group,
    ].slice(-500);
    this.errorConsole.revision++;
    this.emit("onErrorConsoleChanged", undefined);
    return group.id;
  }
  async readErrorConsole() {
    return structuredClone(this.errorConsole);
  }
  async openErrorConsole(groupId: string | null = null) {
    this.errorConsole.selectedId = groupId;
    this.errorConsole.revision++;
    this.emit("onErrorConsoleChanged", undefined);
    // Capture presents the same console within the browser's single window.
    window.dispatchEvent(new CustomEvent("capture:open-error-console"));
  }
  onErrorConsoleChanged: Platform["onErrorConsoleChanged"] = (callback) =>
    this.subscribe("onErrorConsoleChanged", callback);

  private data = createFixtures();
  private favorites: FavoriteNode[] = [{ type: "topic", id: "observations" }];
  private smartFolders: SmartFolder[] = [];
  private sequence = 0;
  private refuseNextTopic = true;
  private annotationConflict = false;
  private refuseNextFavorite = true;
  private upgrade: import("../Platform").LibraryUpgrade = { state: "idle" };
  private upgradeAttempts = 0;
  private upgradePolls = 0;
  private refreshAttempts = 0;
  private failPdfBookmarkWrite = true;
  private failPdfBookmarkDeletionIndex = true;
  private failPdfTagWrite = true;
  private scenario = new URLSearchParams(location.search).get("scenario");
  private listeners = new Map<EventName, Set<(value: never) => void>>();
  private publisherJavascriptAllowed = false;
  private indexedDbAllowed = false;
  private persistMainWindowView = false;
  private easyPrivacyEnabled = true;
  private fetchSettings: FetchSettings = {
    easyPrivacyRefreshDays: "4",
    refererAllowed: false,
    gzipAllowed: false,
    httpAllowed: false,
    connectNonstandardPortsAllowed: false,
    maxRedirects: "3",
    loaderTimeoutSecs: "10",
    feedTimeoutSecs: "10",
    feedMaxBodyBytes: "10485760",
  };
  private importMaxBytes = 64 * 1024 * 1024;
  private refreshOnStartup = false;
  private settingsAttempts = 0;
  private failsNextDownload = this.scenario === "missing-body-failure";
  private get hasMissingBody() {
    return !!this.scenario?.includes("missing-body");
  }
  private theme = "light";

  constructor(theme: "light" | "dark" = "light") {
    this.theme = theme;
    if (this.scenario === "pdf-bookmarks-read-only") {
      this.data.articles.push({
        ...structuredClone(capturePdf),
        color: "blue",
      });
      this.data.assignments[capturePdf.id] = ["projects"];
    }
    if (this.scenario === "reader-overflow") {
      this.data.articles.push(...createReaderOverflowFixtures());
    }
    if (
      this.scenario === "reading-time" ||
      this.scenario === "reading-time-summary"
    ) {
      this.view =
        this.scenario === "reading-time-summary" ? "summary" : "reader";
      this.article("garden").content =
        `<p>Short <strong>article</strong>.</p><p style="display: none">${"hidden ".repeat(401)}</p>`;
      this.article("water").content = "你好世界。".repeat(201);
      this.article("wood").content = "![Workshop](../images/capture/wood.png)";
    }
    if (this.scenario === "article-load") {
      this.view = "reader";
      this.article("water").content = "";
    }
    if (this.scenario === "reader-long-title") {
      this.view = "reader";
      this.article("garden").title =
        "The Brooklyn Bridge Should Have Been Impossible in 1870: The Extraordinary Engineering Feat That Changed New York";
      this.article("garden").content = "<p>Short article body.</p>";
    }
    if (this.scenario === "section-links") {
      this.view = "reader";
      this.article("garden").content =
        `[Jump to the end](#end) and [another article](https://fieldnotes.example/water)\n\n${"Text.\n\n".repeat(100)}<h2 id="end">The end</h2>`;
    }
    if (this.hasMissingBody) {
      this.view = "summary";
      this.article("garden").content = "";
      if (this.scenario === "missing-body-and-summary")
        this.article("garden").summary = "";
    }
    if (this.scenario === "favicon-placement") {
      this.view = "reader";
      this.article("garden").favicon = "../images/capture/garden.png";
    }
    if (this.scenario === "feed-description") {
      const first = this.data.feeds[0];
      first.summary = createFeedDescription();
      this.data.feeds.push({
        ...first,
        id: "undescribed",
        url: "https://undescribed.example/feed.xml",
        title: "Undescribed",
        summary: undefined,
      });
    }
    if (this.scenario === "feed-article-view") {
      this.view = "reader";
      const first = this.data.feeds[0];
      this.data.feeds.push({
        ...first,
        id: "garden-notes",
        url: "https://garden.example/feed.xml",
        title: "Garden notes",
        articleView: "reader",
      });
    }
    if (this.scenario === "sidebar-height") {
      const fixture = createSidebarHeightFixtures();
      this.data.topics.push(...fixture.topics);
      this.favorites = fixture.favorites;
    }
    if (
      this.scenario === "sidebar-sticky" ||
      new URLSearchParams(location.search).get("fixture") === "favorite-groups"
    ) {
      const fixture = createStickyFavoriteFixtures(
        new URLSearchParams(location.search).get("legacyGroupPaths") === "true"
      );
      this.data.topics.push(...fixture.topics);
      this.favorites = fixture.favorites;
    }
    if (this.scenario?.startsWith("favorite-destination")) {
      this.favorites.push(
        {
          type: "group",
          id: "work",
          title: "Work",
          children: [
            { type: "group", id: "notes-one", title: "Notes", children: [] },
            { type: "group", id: "notes-two", title: "Notes", children: [] },
          ],
        },
        { type: "group", id: "personal", title: "Personal", children: [] },
        { type: "group", id: "literal", title: "Work / Notes", children: [] }
      );
    }
    if (["refresh-failure", "refresh-all-fail"].includes(this.scenario ?? "")) {
      this.data.feeds.push({
        ...this.data.feeds[0],
        id: "workshop",
        title: "Workshop",
        url: additionalFeedUrl,
        members: [],
      });
    }
    if (this.scenario === "refresh-many-failures") {
      for (let i = 1; i < 14; i++)
        this.data.feeds.push({
          ...this.data.feeds[0],
          id: `failed-${i}`,
          title: `Additional feed ${i}`,
          url: `https://feed-${i}.example/feed.xml`,
          members: [],
        });
    }
  }
  private sidebar = true;
  private xagaColors = true;
  private view = "reader";
  private prefs = { fontFamily: "system", fontSize: 18, lineHeight: 1.6 };

  private subscribe<K extends EventName>(
    name: K,
    callback: Parameters<Platform[K]>[0]
  ) {
    const listeners = this.listeners.get(name) ?? new Set();
    const listener = callback as (value: never) => void;
    listeners.add(listener);
    this.listeners.set(name, listeners);
    return Promise.resolve(() => {
      listeners.delete(listener);
    });
  }
  private emit<K extends EventName>(name: K, value: EventValue<K>) {
    this.listeners
      .get(name)
      ?.forEach((callback) => callback(structuredClone(value) as never));
  }
  private unsupported(operation: string): never {
    throw {
      code: "app:error",
      message: `${operation} is unavailable in browser capture mode.`,
      detail: "Use the native Xaga app for this operation.",
    };
  }
  private article(id: string) {
    const article = this.data.articles.find((value) => value.id === id);
    if (!article)
      throw {
        code: "entry:not-found",
        message: "This example article is unavailable.",
        detail: id,
      };
    return article;
  }
  private topic(id: string) {
    const topic = this.data.topics.find((value) => value.id === id);
    if (!topic) return this.unsupported("Unknown Topic");
    return topic;
  }
  private project<T extends Entry | Topic | (typeof this.data.feeds)[number]>(
    value: T
  ): T {
    return structuredClone({
      ...value,
      ...(value.__kind === "entry" && {
        isSaved: this.isSaved(value),
        tagIds: this.data.assignments[value.id] ?? [],
      }),
      isFavorite: favoriteTargets(this.favorites).some(
        (favorite) =>
          favorite.type === value.__kind &&
          "id" in favorite &&
          favorite.id === value.id
      ),
    });
  }
  // The capture platform supplies the same payload fields as the native backend.
  private isSaved(entry: Entry) {
    const article = this.data.articles.find(({ id }) => id === entry.id);
    return (
      !!entry.color ||
      !!article?.comment ||
      !!this.data.assignments[entry.id]?.length ||
      !!article?.annotations.length
    );
  }
  private annotations() {
    return this.data.articles.flatMap((article) =>
      article.annotations.map((annotation) => ({
        ...annotation,
        tagIds: this.data.assignments[annotation.id] ?? [],
        url: article.url,
      }))
    );
  }
  private filter(values: ListEntity[], filter: Filter = "all") {
    return structuredClone(
      values.filter((value) => {
        const entry = "isFavorite" in value;
        if (filter === "unread") return entry && value.isUnread;
        if (filter === "bookmarked") return entry && !!value.color;
        if (filter === "saved") return value.isSaved === true;
        if (filter === "archived") return entry && !value.isUnread;
        return true;
      })
    );
  }
  private counts(ids: string[]) {
    return {
      entryCount: ids.length,
      unreadCount: ids.filter((id) =>
        this.data.articles.some((a) => a.id === id && a.isUnread)
      ).length,
    };
  }
  /** A collection's counts, which include how many of its members are Saved. */
  private collectionCounts(ids: string[]) {
    const annotationIds = new Set(this.annotations().map(({ id }) => id));
    return {
      ...this.counts(ids),
      savedCount: ids.filter((id) => {
        const article = this.data.articles.find((a) => a.id === id);
        return article ? this.isSaved(article) : annotationIds.has(id);
      }).length,
    };
  }
  private changed() {
    this.emit("onEmbeddingsChanged", undefined);
  }
  private entryChange(
    id: string,
    patch: Partial<Entry>,
    event: "onUnreadChanged" | "onBookmarkChanged"
  ) {
    Object.assign(this.article(id), patch);
    const value = this.project(this.article(id));
    if (event === "onUnreadChanged") this.emit(event, [value]);
    else this.emit(event, value);
    return value;
  }
  quitApp: Platform["quitApp"] = async () => {};

  getLibraryStatus: Platform["getLibraryStatus"] = async () => {
    const kind =
      this.scenario === "upgrade-status-change" && this.readOnlyContinued
        ? "pending-other"
        : this.scenario?.replace("upgrade-", "");
    const cause: import("../Platform").LibraryReadOnlyCause | null =
      kind === "newer"
        ? "newer"
        : kind === "pending-other"
          ? "pending_other_version"
          : kind === "resume" ||
              kind === "resume-earlier" ||
              kind === "unversioned-pending"
            ? "pending_upgrade"
            : kind === "invalid"
              ? "invalid_metadata"
              : kind === "unversioned"
                ? "unversioned"
                : this.scenario?.startsWith("upgrade-")
                  ? "older"
                  : (await this.isLibraryReadOnly())
                    ? "lock_unavailable"
                    : null;
    return {
      path: await this.getLibrary(),
      appVersion: "0.20",
      storedVersion:
        kind === "unversioned" ||
        kind === "unversioned-pending" ||
        kind === "invalid"
          ? null
          : kind === "resume-earlier"
            ? "0.18"
            : kind?.startsWith("layout")
              ? "0.17"
              : kind === "newer"
                ? "0.21"
                : cause === "older" || cause?.startsWith("pending")
                  ? "0.19"
                  : "0.20",
      pendingTarget:
        kind === "pending-other"
          ? "0.21"
          : kind === "resume-earlier"
            ? "0.19"
            : kind === "resume" || kind === "unversioned-pending"
              ? "0.20"
              : null,
      readOnlyCause: cause,
      openBlocked:
        kind === "unversioned" ||
        kind === "unversioned-pending" ||
        kind === "invalid" ||
        (kind?.startsWith("layout") ?? false),
      metadataError:
        kind === "invalid"
          ? "The library version metadata is malformed."
          : null,
    };
  };
  startLibraryUpgrade: Platform["startLibraryUpgrade"] = async (
    path,
    backup
  ) => {
    if (this.upgrade.state === "running" || this.upgrade.state === "succeeded")
      return structuredClone(this.upgrade);
    if (path !== (await this.getLibrary()))
      throw new Error("Selected library changed");
    this.upgradeAttempts += 1;
    this.upgradePolls = 0;
    this.upgrade = {
      state: "running",
      progress: {
        phase: backup ? "backing_up" : "converting",
        converted: backup ? 0 : 2,
        unchanged: 1,
        reconciled: 3,
      },
    };
    return structuredClone(this.upgrade);
  };
  getLibraryUpgrade: Platform["getLibraryUpgrade"] = async () => {
    if (
      this.scenario === "upgrade-poll-failure" &&
      this.upgrade.state === "running" &&
      this.upgradePolls++ === 0
    )
      throw new Error("fixture polling interruption");
    if (this.upgrade.state === "running" && ++this.upgradePolls >= 3) {
      this.upgrade =
        [
          "upgrade-failure",
          "upgrade-read-failure",
          "upgrade-backup-failure",
        ].includes(this.scenario ?? "") && this.upgradeAttempts === 1
          ? {
              state: "failed",
              readError:
                this.scenario === "upgrade-read-failure"
                  ? "Fixture read handle unavailable"
                  : null,
              message:
                this.scenario === "upgrade-backup-failure"
                  ? "Could not back up the library."
                  : "Library upgrade incomplete. Resolve the reported problems and retry with this Xaga version.",
              errors: [
                "A library file could not be converted. Check its permissions and retry.",
              ],
            }
          : {
              state: "succeeded",
              report: {
                converted: 2,
                unchanged: 1,
                reconciled: 3,
                skipped:
                  this.scenario === "upgrade-skipped"
                    ? ["entries/garden.md"]
                    : [],
                errors: [],
              },
            };
    }
    return structuredClone(this.upgrade);
  };
  restartAfterLibraryUpgrade: Platform["restartAfterLibraryUpgrade"] =
    async () =>
      "The library upgrade completed, but Xaga could not restart. Try again, or close Xaga and reopen this library.";
  getLibrary: Platform["getLibrary"] = async () => "/examples/Capture library";
  private readOnlyOverride: boolean | null = null;
  /** Stands in for a write-ownership change found when the window gains focus. */
  setLibraryReadOnly(readOnly: boolean) {
    this.readOnlyOverride = readOnly;
    this.emit("onLibraryModeChanged", readOnly);
  }
  isLibraryReadOnly: Platform["isLibraryReadOnly"] = async () => {
    if (this.readOnlyOverride !== null) return this.readOnlyOverride;
    if (this.scenario === "read-only-delayed")
      await new Promise((resolve) => setTimeout(resolve, 500));
    return (
      this.scenario === "read-only" ||
      this.scenario === "read-only-delayed" ||
      this.scenario === "missing-body-read-only" ||
      this.scenario === "model-download-read-only" ||
      this.scenario === "startup-view-read-only" ||
      this.scenario === "pdf-bookmarks-read-only" ||
      !!this.scenario?.startsWith("upgrade-")
    );
  };
  private readOnlyContinued = false;
  continueLibraryReadOnly: Platform["continueLibraryReadOnly"] = async () => {
    this.readOnlyContinued = true;
    this.emit("onEmbeddingStartupChanged", await this.embeddingStartupState());
  };
  private modelState: import("../Platform").EmbeddingStartupStatus = {
    state: "missing",
  };
  onEmbeddingStartupChanged: Platform["onEmbeddingStartupChanged"] = (
    callback
  ) => {
    const dispose = this.subscribe("onEmbeddingStartupChanged", callback);
    const finishStartup = () => this.setModelStartupState("available");
    if (this.scenario?.startsWith("startup-view-"))
      window.addEventListener("capture:finish-startup", finishStartup);
    const onStorage = (event: StorageEvent) => {
      if (event.key !== "capture-document-indexing") return;
      this.applyDocumentIndexing(event.newValue !== "false");
    };
    window.addEventListener("storage", onStorage);
    return dispose.then((unsubscribe) => () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener("capture:finish-startup", finishStartup);
      unsubscribe();
    });
  };
  private setModelStartupState(
    state: import("../Platform").EmbeddingStartupState,
    detail: Partial<import("../Platform").EmbeddingStartupStatus> = {}
  ) {
    this.modelState = { state, ...detail };
    this.emit("onEmbeddingStartupChanged", this.modelState);
  }
  private modelDownloadAttempts = 0;
  getModelDownloadPrompt: Platform["getModelDownloadPrompt"] = async () =>
    sessionStorage.getItem("capture-model-download-prompt") !== "false";
  setModelDownloadPrompt: Platform["setModelDownloadPrompt"] = async (
    value
  ) => {
    sessionStorage.setItem("capture-model-download-prompt", String(value));
  };
  private documentIndexing =
    globalThis.localStorage?.getItem("capture-document-indexing") !== "false";
  setDocumentIndexing: Platform["setDocumentIndexing"] = async (enabled) => {
    globalThis.localStorage?.setItem(
      "capture-document-indexing",
      String(enabled)
    );
    this.applyDocumentIndexing(enabled);
  };
  private indexStatus?: IndexStatus;
  /** Stands in for a change of the native index status while the app runs. */
  setIndexStatus(status: IndexStatus | undefined) {
    this.indexStatus = status;
    void this.getIndexStatus().then((current) =>
      this.emit("onIndexStatusChanged", current)
    );
  }
  private indexReadsFail = false;
  /** Makes reads of the index fail while its status stays the same. */
  setIndexReadsFail(fail: boolean) {
    this.indexReadsFail = fail;
  }
  getIndexStatus: Platform["getIndexStatus"] = async () => {
    if (this.indexStatus) return this.indexStatus;
    if ((await this.isLibraryReadOnly()) && !this.readOnlyContinued)
      return { state: "preparing" };
    if (!this.documentIndexing) return { state: "off" };
    if (this.scenario === "index-not-built") return { state: "not_built" };
    if (
      this.scenario === "index-failed" ||
      (this.scenario === "upgrade-read-failure" &&
        this.upgrade.state === "failed")
    )
      return { state: "failed" };
    if (
      this.scenario?.startsWith("startup-view-") &&
      this.modelState.state !== "available"
    )
      return { state: "preparing" };
    const { state } = await this.getIndexRebuild();
    if (state === "preparing") return { state };
    const missing =
      state === "vectors" ? state : state === "idle" ? "nothing" : "rows";
    return { state: "ready", missing };
  };
  onIndexStatusChanged: Platform["onIndexStatusChanged"] = async (callback) => {
    const announce = () => void this.getIndexStatus().then(callback);
    const stops = await Promise.all([
      this.onEmbeddingStartupChanged(announce),
      this.onIndexRebuildChanged(announce),
      this.subscribe("onIndexStatusChanged", announce),
    ]);
    return () => stops.forEach((stop) => stop());
  };
  private async requireIndex() {
    const status: IndexStatus = await this.getIndexStatus();
    const code = {
      preparing: "index:preparing",
      not_built: "index:not-built",
      failed: "index:unavailable",
      off: undefined,
      ready: this.indexReadsFail ? "app:error" : undefined,
    }[status.state];
    if (code)
      throw { code, message: "The library index can’t be read.", detail: "" };
  }
  /** Feeds and Topics are listed without the index, but their counts are not known. */
  private async markUnknownCounts<T extends { countPending?: boolean }>(
    collections: T[]
  ): Promise<T[]> {
    const { state } = await this.getIndexStatus();
    if (state === "ready") return collections;
    return collections.map((value) => ({
      ...value,
      unreadCount: 0,
      savedCount: 0,
      countPending: true,
    }));
  }
  private indexRebuildAttempts = 0;
  private setIndexRebuild(rebuild: RebuildState) {
    globalThis.localStorage?.setItem(
      "capture-index-rebuild",
      JSON.stringify(rebuild)
    );
    this.emit("onIndexRebuildChanged", rebuild);
  }
  getIndexRebuild: Platform["getIndexRebuild"] = async () =>
    JSON.parse(
      globalThis.localStorage?.getItem("capture-index-rebuild") ??
        '{"state":"idle"}'
    );
  estimateIndexRebuild: Platform["estimateIndexRebuild"] = async () => ({
    records: 12000,
    rowSeconds: 24,
    vectorSeconds: 960,
  });
  rebuildIndex: Platform["rebuildIndex"] = async () => {
    this.indexRebuildAttempts += 1;
    const failed =
      this.scenario === "index-rebuild-failure" &&
      this.indexRebuildAttempts === 1;
    const step = this.scenario === "index-rebuild-progress" ? 1000 : 150;
    this.setIndexRebuild({ state: "preparing" });
    const states: RebuildState[] = [
      { state: "rows", done: 3000, total: 12000 },
      ...(failed
        ? [{ state: "failed" } as const]
        : [
            { state: "vectors", done: 6000, total: 12000 } as const,
            { state: "idle" } as const,
          ]),
    ];
    states.forEach((state, index) =>
      setTimeout(() => this.setIndexRebuild(state), step * (index + 1))
    );
  };
  onIndexRebuildChanged: Platform["onIndexRebuildChanged"] = (callback) => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === "capture-index-rebuild" && event.newValue)
        callback(JSON.parse(event.newValue));
    };
    window.addEventListener("storage", onStorage);
    return this.subscribe("onIndexRebuildChanged", callback).then(
      (dispose) => () => {
        window.removeEventListener("storage", onStorage);
        dispose();
      }
    );
  };
  getReadingHistoryEnabled: Platform["getReadingHistoryEnabled"] = async () =>
    globalThis.localStorage?.getItem("capture-reading-history") === "true";
  setReadingHistoryEnabled: Platform["setReadingHistoryEnabled"] = async (
    enabled
  ) => {
    globalThis.localStorage?.setItem(
      "capture-reading-history",
      String(enabled)
    );
  };

  onReadingHistoryEnabled: Platform["onReadingHistoryEnabled"] = (callback) => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === "capture-reading-history")
        callback(event.newValue === "true");
    };
    window.addEventListener("storage", onStorage);
    return this.subscribe("onReadingHistoryEnabled", callback).then(
      (dispose) => () => {
        window.removeEventListener("storage", onStorage);
        dispose();
      }
    );
  };
  onReadingHistoryCleared: Platform["onReadingHistoryCleared"] = (callback) => {
    const onStorage = (event: StorageEvent) => {
      if (event.key !== "capture-history-cleared") return;
      this.historyPosition = { current: 0, last: 0 };
      this.historyVisits = [];
      this.historyDestinations.clear();
      callback();
    };
    window.addEventListener("storage", onStorage);
    return this.subscribe("onReadingHistoryCleared", callback).then(
      (dispose) => () => {
        window.removeEventListener("storage", onStorage);
        dispose();
      }
    );
  };
  private historyVisits: HistoryVisit[] = JSON.parse(
    globalThis.localStorage?.getItem("capture-history-visits") ?? "[]"
  );
  private historyPosition: import("../../readingHistory").HistoryNavigationPosition =
    JSON.parse(
      globalThis.localStorage?.getItem("capture-history-position") ??
        '{"current":0,"last":0}'
    );
  private historyDestinations = new Map<
    number,
    import("../../readingHistory").HistoryDestination
  >(
    JSON.parse(
      globalThis.localStorage?.getItem("capture-history-navigation") ?? "[]"
    )
  );
  hasSavedReadingHistory: Platform["hasSavedReadingHistory"] = async () =>
    JSON.parse(
      globalThis.localStorage?.getItem("capture-history-visits") ?? "[]"
    ).length > 0 ||
    JSON.parse(
      globalThis.localStorage?.getItem("capture-history-navigation") ?? "[]"
    ).length > 0;
  clearReadingHistory: Platform["clearReadingHistory"] = async () => {
    globalThis.localStorage?.removeItem("capture-history-visits");
    globalThis.localStorage?.removeItem("capture-history-position");
    globalThis.localStorage?.removeItem("capture-history-navigation");
    this.historyPosition = { current: 0, last: 0 };
    this.historyVisits = [];
    this.historyDestinations.clear();
    globalThis.localStorage?.setItem(
      "capture-history-cleared",
      crypto.randomUUID()
    );
    this.emit("onReadingHistoryCleared", undefined);
  };
  recordHistoryVisit: Platform["recordHistoryVisit"] = async (
    entryId,
    articleView
  ) => {
    if (
      !(await this.getReadingHistoryEnabled()) ||
      (await this.isLibraryReadOnly())
    )
      return null;
    const visitedAt = new Date().toISOString();
    this.historyVisits.push({
      entryId,
      visitedAt,
      articleView: articleView ?? null,
    });
    this.saveHistoryVisits();
    return visitedAt;
  };
  private saveHistoryVisits() {
    globalThis.localStorage?.setItem(
      "capture-history-visits",
      JSON.stringify(this.historyVisits)
    );
  }
  getHistoryNavigation: Platform["getHistoryNavigation"] = async () =>
    this.historyPosition;
  findHistoryDestination: Platform["findHistoryDestination"] = async (
    cursor,
    forward
  ) => {
    const step = forward ? 1 : -1;
    for (
      let index = cursor + step;
      index > 0 && index <= this.historyPosition.last;
      index += step
    ) {
      const route = this.historyDestinations.get(index);
      if (!route) continue;
      const article = this.data.articles.find(({ id }) => id === route.entryId);
      if (route.entryId && (!article || article.isTrashed)) continue;
      return { index, route, url: article?.url ?? null };
    }
    return null;
  };
  editHistoryNavigation: Platform["editHistoryNavigation"] = async (edit) => {
    if (
      !(await this.getReadingHistoryEnabled()) ||
      (await this.isLibraryReadOnly())
    )
      return null;
    let visitedAt: string | null = null;
    if (edit.action === "move") {
      this.historyPosition = { ...this.historyPosition, current: edit.index };
    } else {
      const current =
        edit.replace && this.historyPosition.current
          ? this.historyPosition.current
          : this.historyPosition.current + 1;
      const last = edit.replace
        ? Math.max(this.historyPosition.last, current)
        : current;
      this.historyDestinations.set(current, edit.destination);
      const { entryId, articleView, openedFromHistory } = edit.destination;
      if (entryId && !openedFromHistory && edit.recordVisit)
        visitedAt = await this.recordHistoryVisit(
          entryId,
          articleView ?? undefined
        );
      for (const index of this.historyDestinations.keys())
        if (index > last) this.historyDestinations.delete(index);
      this.historyPosition = { current, last };
    }
    globalThis.localStorage?.setItem(
      "capture-history-position",
      JSON.stringify(this.historyPosition)
    );
    globalThis.localStorage?.setItem(
      "capture-history-navigation",
      JSON.stringify([...this.historyDestinations])
    );
    return { ...this.historyPosition, visitedAt };
  };
  listHistoryYears: Platform["listHistoryYears"] = async () => {
    const current = new Date().getFullYear();
    return [
      ...new Set(
        this.historyVisits.map(({ visitedAt }) =>
          new Date(visitedAt).getFullYear()
        )
      ),
    ]
      .filter((year) => year < current)
      .sort((a, b) => b - a);
  };
  /** The articles visited in a period, latest visit first, those in Trash included. */
  private historyRows(
    period: import("../../readingHistory").HistoryPeriod,
    asOf: string
  ) {
    const now = new Date(asOf);
    const year = now.getFullYear();
    const dayMs = 24 * 60 * 60 * 1000;
    let start = new Date(year, now.getMonth(), now.getDate());
    let end = now;
    if (period.type === "lastSevenDays")
      start = new Date(now.valueOf() - 7 * dayMs);
    if (period.type === "lastThirtyDays")
      start = new Date(now.valueOf() - 30 * dayMs);
    if (period.type === "yearToDate") start = new Date(year, 0, 1);
    if (period.type === "year") {
      start = new Date(period.year, 0, 1);
      end = new Date(new Date(period.year + 1, 0, 1).valueOf() - 1);
    }
    const compare = (left: HistoryVisit, right: HistoryVisit) =>
      right.visitedAt.localeCompare(left.visitedAt) ||
      right.entryId.localeCompare(left.entryId);
    const latest = new Map<string, HistoryVisit>();
    for (const visit of this.historyVisits) {
      const timestamp = new Date(visit.visitedAt);
      if (timestamp < start || timestamp > end) continue;
      const previous = latest.get(visit.entryId);
      if (!previous || compare(visit, previous) < 0)
        latest.set(visit.entryId, visit);
    }
    const rows = [...latest.values()].sort(compare).flatMap((visit) => {
      const article = this.data.articles.find(({ id }) => id === visit.entryId);
      return article ? [{ visit, article }] : [];
    });
    return { rows, compare };
  }
  countHistoryEntries: Platform["countHistoryEntries"] = async (
    signal,
    periods,
    asOf,
    filter
  ) => {
    signal.throwIfAborted();
    if (filter !== "all") await this.requireIndex();
    return periods.map((period) => {
      const { rows } = this.historyRows(period, asOf);
      if (filter === "all") return rows.length;
      return rows.filter(
        ({ article }) =>
          !article.isTrashed &&
          (filter === "unread" ? article.isUnread : this.isSaved(article))
      ).length;
    });
  };
  /** Every item outside Trash that carries the Tags and contains the words. */
  private async libraryItems({ tagIds, text }: LibraryFilter) {
    const items = await this.listAllEntities(
      new AbortController().signal,
      "all"
    );
    const lower = text.trim().toLowerCase();
    return items.filter(
      (item) =>
        tagIds.every((id) => item.tagIds?.includes(id)) &&
        ("isFavorite" in item
          ? [
              item.title,
              item.url,
              this.data.articles.find((a) => a.id === item.id)?.summary,
            ]
          : [item.title]
        ).some((value) => value?.toLowerCase().includes(lower))
    );
  }
  /** The IDs of what the favorites in a folder list, each once, without Trash. */
  private async folderMembers(
    signal: AbortSignal,
    nodes: FavoriteNode[],
    asOf: string
  ): Promise<string[]> {
    const lists = await Promise.all(
      favoriteTargets(nodes).map(async (target): Promise<string[]> => {
        const ids = (items: { id: string }[]) => items.map(({ id }) => id);
        switch (target.type) {
          case "entry":
            return [target.id];
          case "feed":
            return ids(
              this.data.feeds.find(({ id }) => id === target.id)?.members ?? []
            );
          case "topic":
            return this.data.topics.some(({ id }) => id === target.id)
              ? ids(
                  await this.listTopicEntities(
                    signal,
                    target.id,
                    "all",
                    "timestamp"
                  )
                )
              : [];
          case "site":
            return ids(
              await this.listSiteEntries(signal, target.hostname, "all")
            );
          case "tag":
            return ids(await this.listTagEntities(signal, [target.id], "all"));
          case "smart-folder":
            try {
              const { entities } = await this.evaluateSmartFolder(
                signal,
                target.id,
                true
              );
              return ids(entities);
            } catch {
              // A folder with missing criteria lists nothing.
              return [];
            }
          case "history": {
            const period = historyPeriodFromId(target.id);
            return period && (await this.getReadingHistoryEnabled())
              ? ids(
                  this.historyRows(period, asOf).rows.map(
                    ({ article }) => article
                  )
                )
              : [];
          }
        }
      })
    );
    const live = new Set(
      (await this.listAllEntities(signal, "all")).map(({ id }) => id)
    );
    return [...new Set(lists.flat())].filter((id) => live.has(id));
  }
  countFolders: Platform["countFolders"] = async (signal, asOf) =>
    Promise.all(
      favoriteFolders(this.favorites).map(async ({ id, children }) => {
        const members = await this.folderMembers(signal, children, asOf);
        const articles = new Set(this.data.articles.map((a) => a.id));
        return {
          id,
          ...this.collectionCounts(members),
          entryCount: members.filter((member) => articles.has(member)).length,
        };
      })
    );
  listFolderEntities: Platform["listFolderEntities"] = async (
    signal,
    id,
    filter,
    asOf
  ) => {
    const folder = favoriteFolders(this.favorites).find((f) => f.id === id);
    const members = await this.folderMembers(
      signal,
      folder?.children ?? [],
      asOf
    );
    const time = (item: ListEntity) => getEntityDate(item)?.getTime() ?? 0;
    return (await this.listAllEntities(signal, filter))
      .filter((item) => members.includes(item.id))
      .sort((a, b) => time(b) - time(a));
  };
  matchLibrary: Platform["matchLibrary"] = async (
    signal,
    libraryFilter,
    filter,
    periods,
    asOf
  ) => {
    const matches = await this.libraryItems(libraryFilter);
    const passing = this.filter(matches, filter);
    const ids = new Set(passing.map(({ id }) => id));
    const count = (members: string[]) =>
      members.filter((id) => ids.has(id)).length;
    const sites = new Map<string, number>();
    const tags = new Map<string, number>();
    for (const item of passing) {
      if ("isFavorite" in item) {
        const { hostname } = new URL(item.url);
        sites.set(hostname, (sites.get(hostname) ?? 0) + 1);
      }
      for (const id of item.tagIds ?? []) tags.set(id, (tags.get(id) ?? 0) + 1);
    }
    const topics = await Promise.all(
      this.data.topics.map(async ({ id }) => {
        const members = await this.listTopicEntities(
          signal,
          id,
          "all",
          "similarity"
        );
        return [id, count(members.map((m) => m.id))] as const;
      })
    );
    const smartFolders = await Promise.all(
      this.smartFolders.map(async ({ id }) => {
        try {
          const { entities } = await this.evaluateSmartFolder(signal, id, true);
          return [id, count(entities.map((m) => m.id))] as const;
        } catch {
          // A folder with missing criteria lists nothing.
          return [id, 0] as const;
        }
      })
    );
    signal.throwIfAborted();
    return {
      ids: new Set(matches.map(({ id }) => id)),
      all: passing.length,
      feeds: new Map(
        this.data.feeds.map((feed) => [
          feed.id,
          count(feed.members.map((m) => m.id)),
        ])
      ),
      sites,
      topics: new Map(topics),
      tags,
      smartFolders: new Map(smartFolders),
      folders: new Map(
        await Promise.all(
          favoriteFolders(this.favorites).map(
            async ({ id, children }) =>
              [
                id,
                count(await this.folderMembers(signal, children, asOf)),
              ] as const
          )
        )
      ),
      history: new Map(
        periods.map((period) => [
          historyPeriodId(period),
          count(
            this.historyRows(period, asOf).rows.map(({ article }) => article.id)
          ),
        ])
      ),
    };
  };
  listHistoryEntries: Platform["listHistoryEntries"] = async (
    signal,
    period,
    asOf,
    filter,
    text,
    libraryFilter
  ) => {
    signal.throwIfAborted();
    const among =
      libraryFilter &&
      new Set((await this.libraryItems(libraryFilter)).map(({ id }) => id));
    const lower = text.toLowerCase();
    const { rows: visited } = this.historyRows(period, asOf);
    const filtered = filter !== "all" || !!text || !!libraryFilter;
    const rows = visited.filter(
      ({ article }) =>
        !(filtered && article.isTrashed) &&
        (!among || among.has(article.id)) &&
        this.filter([this.project(article)], filter).length > 0 &&
        [article.title, article.url, article.summary].some((value) =>
          value?.toLowerCase().includes(lower)
        )
    );
    return rows.map(({ article, visit: { visitedAt, articleView } }) => ({
      entry: this.project(article),
      visitedAt,
      articleView,
    }));
  };

  private applyDocumentIndexing(enabled: boolean) {
    this.documentIndexing = enabled;
    this.setModelStartupState(
      !enabled
        ? "disabled"
        : this.scenario?.startsWith("model-download-")
          ? "missing"
          : "available"
    );
  }
  requestModelDownload: Platform["requestModelDownload"] = async () => {
    this.setModelStartupState("downloading", {
      filename: "model.onnx",
      bytesReceived: 0,
    });
    this.modelDownloadAttempts += 1;
    const step = this.scenario === "model-download-progress" ? 1000 : 150;
    setTimeout(
      () =>
        this.setModelStartupState("downloading", {
          filename: "model.onnx",
          bytesReceived: 4096,
          totalBytes: 8192,
        }),
      step
    );
    setTimeout(() => this.setModelStartupState("validating"), step * 2);
    setTimeout(() => this.setModelStartupState("installing"), step * 3);
    setTimeout(() => {
      const failed =
        this.scenario === "model-download-failure" &&
        this.modelDownloadAttempts === 1;
      const startupFailed = this.scenario === "model-download-startup-failure";
      const busy =
        this.scenario === "model-download-busy" &&
        this.modelDownloadAttempts === 1;
      this.setModelStartupState(
        failed
          ? "download_failed"
          : startupFailed
            ? "unavailable"
            : busy
              ? "download_busy"
              : "available",
        failed
          ? {
              error: "Fixture model checksum rejection",
              diagnosticId: "model-fixture",
            }
          : startupFailed
            ? { error: "Fixture embedding service startup failure" }
            : {}
      );
    }, step * 4);
  };
  private async seedStartupView() {
    if (this.scenario === "startup-view-miss") return;
    if (this.scenario?.startsWith("startup-view-scrolled")) {
      const source = this.article("garden");
      const ordered = Array.from({ length: 48 }, (_, index) => {
        const id = `viewport-row-${index}`;
        return {
          ...source,
          id,
          title: `Viewport row ${index}`,
          annotations: [],
          url: `https://garden.example/${id}`,
        };
      });
      this.data.articles.push(...ordered);
      this.topic("observations").members = ordered
        .filter(
          ({ id }) =>
            this.scenario !== "startup-view-scrolled-left" ||
            id !== "viewport-row-15"
        )
        .map(({ id }) => ({ id, __kind: "entry" }));
      const rows = ordered.slice(8).map(summarizeStartupRow);
      if (this.scenario === "startup-view-scrolled")
        rows[0].title = "Previous title";
      await saveStartupView(await this.getLibrary(), {
        route: { collectionId: "observations" },
        filter: "all",
        topicSort: "timestamp",
        anchor: rows[0].id,
        rows,
      });
      return;
    }
    if (this.scenario === "startup-view-empty") {
      for (const { id } of this.topic("observations").members)
        this.article(id).isUnread = false;
      await saveStartupView(await this.getLibrary(), {
        route: { collectionId: "observations" },
        filter: "unread",
        topicSort: "timestamp",
        rows: [],
      });
      return;
    }
    if (this.scenario === "startup-view-history") {
      const row = summarizeStartupRow(this.project(this.article("garden")));
      await saveStartupView(await this.getLibrary(), {
        route: { collectionId: "history:today" },
        filter: "all",
        anchor: row.id,
        rows: [
          {
            ...row,
            visitedAt: new Date().toISOString(),
            articleView: "summary",
          },
        ],
      });
      return;
    }
    if (this.scenario === "startup-view-folder") {
      const row = summarizeStartupRow(this.project(this.article("garden")));
      await saveStartupView(await this.getLibrary(), {
        route: { collectionId: "research" },
        filter: "all",
        anchor: row.id,
        rows: [row],
      });
      return;
    }
    await saveStartupView(await this.getLibrary(), {
      route: { collectionId: "observations" },
      filter: this.scenario === "startup-view-unread" ? "unread" : "all",
      topicSort: "similarity",
      selection: { articleId: "garden" },
      anchor: "garden",
      rows:
        this.scenario === "startup-view-match"
          ? [summarizeStartupRow(this.project(this.article("garden")))]
          : [
              {
                id: "garden",
                articleId: "garden",
                kind: "entry",
                title: "Saved garden row",
                color: null,
              },
              {
                id: "stale",
                articleId: "stale",
                kind: "entry",
                title: "Stale saved row",
                color: null,
              },
            ],
    });
  }

  embeddingStartupState: Platform["embeddingStartupState"] = async () => {
    if ((await this.isLibraryReadOnly()) && !this.readOnlyContinued)
      return { state: "awaiting_library_choice" };
    if (this.scenario?.startsWith("startup-view-")) {
      await this.seedStartupView();
      if (!this.documentIndexing) return { state: "disabled" };
      return { state: "initializing" };
    }
    if (!this.documentIndexing) return { state: "disabled" };
    if (this.scenario === "model-download-invalid")
      return { state: "invalid_removed" };
    if (this.scenario?.startsWith("model-download-")) return this.modelState;
    if (this.scenario === "upgrade-model-delayed")
      await new Promise((resolve) => setTimeout(resolve, 500));
    return {
      state:
        this.scenario === "upgrade-model-unavailable"
          ? "unavailable"
          : "available",
    };
  };
  setWindowTitle: Platform["setWindowTitle"] = async (title) => {
    document.title = title;
  };
  setFindEnabled: Platform["setFindEnabled"] = async () => {};
  setHistoryNavigation: Platform["setHistoryNavigation"] = async () => {};
  setFavoritesMenu: Platform["setFavoritesMenu"] = async () => {};
  listFeeds: Platform["listFeeds"] = async () =>
    this.markUnknownCounts(
      this.data.feeds.map((f) =>
        this.project({
          ...f,
          ...this.collectionCounts(f.members.map((m) => m.id)),
        })
      )
    );
  addFeed: Platform["addFeed"] = async (signal, url, savedId) => {
    signal.throwIfAborted();
    if (savedId) {
      const saved = this.data.feeds.find((feed) => feed.id === savedId);
      if (!saved) return this.unsupported("Unknown saved feed");
      return { feed: this.project(saved), entries: this.savedEntries(saved) };
    }
    if (url !== additionalFeedUrl)
      return this.unsupported(`Adding feeds other than ${additionalFeedUrl}`);
    let feed = this.data.feeds.find((f) => f.url === url);
    const isNew = !feed;
    if (!feed) {
      feed = {
        __kind: "feed",
        id: "workshop",
        title: "The workshop",
        url,
        createdAt: captureDate,
        isFavorite: false,
        articleView: null,
        members: [{ __kind: "entry", id: "wood" }],
        ...this.collectionCounts(["wood"]),
      };
      this.data.feeds.push(feed);
    }
    this.changed();
    // Re-adding a saved feed refreshes it, and its list is read from the index.
    return {
      feed: this.project(feed),
      ...(isNew && { entries: this.savedEntries(feed) }),
    };
  };
  /** A saved feed's articles as its `.atom` lists them: unread and uncolored. */
  private savedEntries(feed: { members: { id: string }[] }) {
    const ids = feed.members.map((member) => member.id);
    return this.data.articles
      .filter((article) => ids.includes(article.id))
      .map((article) => ({
        ...this.project(article),
        isUnread: true,
        isSaved: false,
        isFavorite: false,
        color: null,
      })) as Entry[];
  }
  updateFeedSettings: Platform["updateFeedSettings"] = async (
    _signal,
    id,
    title,
    articleView
  ) => {
    const feed = this.data.feeds.find((f) => f.id === id);
    if (!feed) return this.unsupported("Unknown feed");
    feed.title = title;
    feed.articleView = articleView;
    return this.project(feed);
  };
  deleteFeed: Platform["deleteFeed"] = async (_signal, url) => {
    this.data.feeds = this.data.feeds.filter((f) => f.url !== url);
    this.changed();
    return url;
  };
  listEntries: Platform["listEntries"] = async (_signal, url, filter) => {
    // The index has not caught up with a feed that was just added.
    if (this.scenario === "new-feed-unindexed" && url === additionalFeedUrl)
      return [];
    await this.requireIndex();
    const ids =
      this.data.feeds.find((f) => f.url === url)?.members.map((m) => m.id) ??
      [];
    return this.filter(
      this.data.articles
        .filter((a) => ids.includes(a.id))
        .map((a) => this.project(a)),
      filter
    ) as Entry[];
  };
  listAllEntities: Platform["listAllEntities"] = async (_signal, filter) => {
    await this.requireIndex();
    return this.filter(
      [
        ...this.data.articles
          .filter((article) => !article.isTrashed)
          .map((a) => this.project(a)),
        ...this.annotations(),
      ],
      filter
    );
  };
  getAllEntitiesCounts: Platform["getAllEntitiesCounts"] = async () => ({
    ...this.counts(this.data.articles.map((a) => a.id)),
    savedCount: (
      await this.listAllEntities(new AbortController().signal, "saved")
    ).length,
  });
  readEntry: Platform["readEntry"] = async (_signal, id) =>
    this.project(this.article(id));
  /** Import dates by article ID. Another window can import by changing the storage. */
  private get imports(): Record<string, string> {
    return JSON.parse(
      globalThis.localStorage?.getItem("capture-imports") ?? "{}"
    );
  }
  listImportedEntries: Platform["listImportedEntries"] = async (
    signal,
    filter
  ) => {
    signal.throwIfAborted();
    if (this.documentIndexing) await this.requireIndex();
    const { imports } = this;
    const listed = this.data.articles.filter(
      ({ id, isTrashed }) => imports[id] && !isTrashed
    );
    return (
      this.filter(
        listed.map((a) => this.project(a)),
        filter
      ) as Entry[]
    )
      .map((entry) => ({ entry, importedAt: imports[entry.id] }))
      .sort((a, b) => b.importedAt.localeCompare(a.importedAt));
  };
  clearImported: Platform["clearImported"] = async (ids) => {
    const kept = Object.entries(this.imports).filter(
      ([id]) => !ids.includes(id)
    );
    localStorage.setItem(
      "capture-imports",
      JSON.stringify(Object.fromEntries(kept))
    );
    return [];
  };
  listTrashedEntries: Platform["listTrashedEntries"] = async () =>
    this.data.articles
      .filter((article) => article.isTrashed)
      .map((article) => this.project(article));

  setArticleTrashed: Platform["setArticleTrashed"] = async (id, trashed) => {
    const article = this.article(id);
    article.isTrashed = trashed;
    return this.project(article);
  };

  emptyTrash: Platform["emptyTrash"] = async (ids) => {
    const deleted = this.data.articles
      .filter((article) => article.isTrashed && ids.includes(article.id))
      .map((article) => article.id);
    this.data.articles = this.data.articles.filter(
      (article) => !deleted.includes(article.id)
    );
    return deleted;
  };

  readArticleScope: Platform["readArticleScope"] = async (_signal, id) => {
    if (
      id === "garden" &&
      this.annotationConflict &&
      this.scenario === "annotation-conflict-reload-failure"
    ) {
      throw new Error("Fixture could not read edited article.");
    }
    return this.project(this.article(id));
  };
  readArticleAuthors: Platform["readArticleAuthors"] = async (signal) => {
    if (this.scenario !== "slow-authors") return [];
    // Longer than a test waits for the article itself.
    await new Promise((resolve) => setTimeout(resolve, 3_000));
    signal.throwIfAborted();
    return ["Jane Doe"];
  };
  readArticle: Platform["readArticle"] = async (_signal, id) =>
    this.article(id).isTrashed ||
    this.scenario === "read-only" ||
    this.scenario === "read-only-delayed" ||
    this.scenario === "missing-body-read-only" ||
    this.scenario === "pdf-bookmarks-read-only" ||
    !!this.scenario?.startsWith("upgrade-")
      ? this.project(this.article(id))
      : this.entryChange(id, { isUnread: false }, "onUnreadChanged");
  findArticle: Platform["findArticle"] = async (_signal, url) => {
    const a = this.data.articles.find((a) => a.url === url);
    return a ? this.project(a) : null;
  };
  markEntryRead: Platform["markEntryRead"] = async (_signal, id) =>
    this.entryChange(id, { isUnread: false }, "onUnreadChanged");
  markEntriesRead: Platform["markEntriesRead"] = async (_signal, ids) => {
    // The failure scenario refuses the first Entry and saves the others.
    const refused =
      this.scenario === "mark-read-failure" ? ids.slice(0, 1) : [];
    const changed = ids
      .filter((id) => !refused.includes(id))
      .map((id) => {
        const article = this.article(id);
        article.isUnread = false;
        return this.project(article);
      });
    if (changed.length > 0) this.emit("onUnreadChanged", changed);
    return refused.map((id) => ({
      code: "entry:io",
      message: "Could not save fixture read status.",
      detail: "",
      operation: "mark_entries_read",
      target: id,
    }));
  };
  markEntryUnread: Platform["markEntryUnread"] = async (_signal, id) =>
    this.entryChange(id, { isUnread: true }, "onUnreadChanged");
  addBookmark: Platform["addBookmark"] = async (_signal, id, color) => {
    if (
      id === capturePdf.id &&
      this.scenario === "pdf-bookmarks" &&
      this.failPdfBookmarkWrite
    ) {
      this.failPdfBookmarkWrite = false;
      throw { code: "entry:io", message: "Could not save fixture bookmark." };
    }
    return {
      entry: this.entryChange(id, { color }, "onBookmarkChanged"),
      indexUpdated: true,
    };
  };
  deleteBookmark: Platform["deleteBookmark"] = async (_signal, id) => {
    const entry = this.entryChange(
      id,
      { color: undefined },
      "onBookmarkChanged"
    );
    if (
      id === capturePdf.id &&
      this.scenario === "pdf-bookmarks" &&
      this.failPdfBookmarkDeletionIndex
    ) {
      this.failPdfBookmarkDeletionIndex = false;
      this.emit("onError", {
        code: "app:error",
        message: "Could not update fixture Saved index.",
        detail: "",
      });
      return { entry, indexUpdated: false };
    }
    return { entry, indexUpdated: true };
  };
  saveArticle: Platform["saveArticle"] = async (_signal, article) => {
    Object.assign(this.article(article.id), structuredClone(article));
    this.changed();
    return this.project(this.article(article.id));
  };
  readEntryImages: Platform["readEntryImages"] = async (_signal, _id, refs) =>
    refs.map((ref) => captureImages[ref] ?? null);
  recoverEntryImages: Platform["recoverEntryImages"] = async (_signal, id) =>
    this.project(this.article(id));
  createArticleDiagnostic: Platform["createArticleDiagnostic"] = async () =>
    `capture-diagnostic-${++this.sequence}`;
  addArticleDiagnosticEvent: Platform["addArticleDiagnosticEvent"] =
    async () => {};
  getArticleDiagnostic: Platform["getArticleDiagnostic"] = async (id) =>
    id === "model-fixture"
      ? {
          id,
          startedAtMs: 1,
          mode: "model_download",
          outcome: "failed",
          events: [
            {
              elapsedMs: 10,
              source: "native",
              step: "download_validation",
              outcome: "failed",
              code: "model:checksum",
              detail: "Fixture model checksum rejection",
            },
          ],
          droppedEvents: 0,
        }
      : null;
  addAnnotation: Platform["addAnnotation"] = async (_signal, input) => {
    const article = this.article(input.reference);
    if (
      article.id === "garden" &&
      !this.annotationConflict &&
      this.scenario?.startsWith("annotation-conflict")
    ) {
      this.annotationConflict = true;
      article.content = "A new paragraph from the external editor.";
      emitDocumentConflict({ kind: "entry", id: article.id });
      throw {
        code: "entry:external-edit",
        message: "Fixture annotation save was rejected.",
        detail: "",
      };
    }
    const existing = article.annotations.find((a) => a.id === input.id);
    const annotation: Annotation = {
      ...structuredClone(input),
      __kind: "annotation",
      isSaved: true,
      createdAt: existing?.createdAt ?? captureDate,
      updatedAt: captureDate,
    };
    article.annotations = [
      ...article.annotations.filter((a) => a.id !== input.id),
      annotation,
    ];
    this.emit("onAnnotationChanged", { ...annotation, url: article.url });
    this.changed();
    return this.project(article);
  };
  setArticleComment: Platform["setArticleComment"] = async (
    id,
    annotationId,
    comment
  ) => {
    const article = this.article(id);
    if (annotationId !== undefined) {
      const annotation = article.annotations.find(
        (value) => value.id === annotationId
      );
      if (!annotation) throw new Error("Annotation missing");
      annotation.comment = comment;
    } else {
      const hadComment = !!article.comment;
      article.comment = comment;
      if (hadComment !== !!article.comment)
        this.emit("onBookmarkChanged", this.project(article));
    }
    this.changed();
    return this.project(article);
  };

  deleteAnnotation: Platform["deleteAnnotation"] = async (_signal, input) => {
    const article = this.article(input.reference);
    article.annotations = article.annotations.filter((a) => a.id !== input.id);
    delete this.data.assignments[input.id];
    this.emit("onAnnotationDeleted", input.id);
    this.changed();
    return this.project(article);
  };
  replaceAnnotation: Platform["replaceAnnotation"] = async (
    _signal,
    oldId,
    input,
    preserveComment
  ) => {
    const article = this.article(input.reference);
    const old = article.annotations.find(
      (annotation) => annotation.id === oldId
    );
    if (preserveComment && !old) throw new Error("Annotation missing");
    const annotation: Annotation = {
      ...structuredClone(input),
      comment: preserveComment && old ? old.comment : input.comment,
      __kind: "annotation",
      isSaved: true,
      createdAt: captureDate,
      updatedAt: captureDate,
    };
    article.annotations = [
      ...article.annotations.filter((a) => a.id !== oldId),
      annotation,
    ];
    this.data.assignments[input.id] = this.data.assignments[oldId] ?? [];
    delete this.data.assignments[oldId];
    this.emit("onAnnotationReplaced", {
      oldId,
      entity: { ...annotation, url: article.url },
    });
    this.changed();
    return this.project(article);
  };
  listTopics: Platform["listTopics"] = async () =>
    this.markUnknownCounts(
      this.data.topics.map((t) =>
        this.project({
          ...t,
          ...this.collectionCounts(t.members.map((m) => m.id)),
        })
      )
    );
  readTopic: Platform["readTopic"] = async (signal, id) =>
    (await this.listTopics(signal)).find((t) => t.id === id) ??
    this.unsupported("Unknown Topic");
  createTopic: Platform["createTopic"] = async (signal, input) => {
    signal.throwIfAborted();
    if (this.scenario === "topic-save-failure" && this.refuseNextTopic) {
      this.refuseNextTopic = false;
      throw {
        code: "topic:io",
        message: "Couldn’t save the Topic.",
        detail: "Capture refusal",
      };
    }
    const topic: Topic = {
      ...input,
      __kind: "topic",
      id: `capture-topic-${++this.sequence}`,
      createdAt: captureDate,
      members: [],
      isFavorite: false,
      entryCount: 0,
      unreadCount: 0,
      savedCount: 0,
    };
    this.data.topics.push(topic);
    this.changed();
    return this.project(topic);
  };
  saveTopic: Platform["saveTopic"] = async (signal, topic) => {
    if (this.scenario === "topic-conflict" && this.refuseNextTopic) {
      this.refuseNextTopic = false;
      const saved = this.topic(topic.id);
      saved.title = "Observations from the external editor";
      saved.members = [{ __kind: "entry", id: "water" }];
      emitDocumentConflict({ kind: "topic", id: topic.id });
      throw {
        code: "topic:external-edit",
        message: "Fixture topic save was rejected.",
        detail: "",
      };
    }
    Object.assign(this.topic(topic.id), structuredClone(topic));
    this.changed();
    return this.readTopic(signal, topic.id);
  };
  deleteTopic: Platform["deleteTopic"] = async (
    _signal,
    id,
    smartFolderIds
  ) => {
    this.requireImpact({ topicId: id }, smartFolderIds);
    this.data.topics = this.data.topics.filter((t) => t.id !== id);
    this.changed();
  };
  listSimilarTopics: Platform["listSimilarTopics"] = async (signal, id) => {
    signal.throwIfAborted();
    await this.requireIndex();
    if (id === "water") return [];
    if (id === "wood") return null;
    const topic = this.data.topics.find(({ id }) => id === "observations");
    return topic ? [{ id: topic.id, title: topic.title }] : [];
  };

  private startupTopicRequests = 0;
  listTopicEntities: Platform["listTopicEntities"] = async (
    signal,
    id,
    filter
  ) => {
    if (id === "observations" && this.startupTopicRequests++ === 0) {
      if (this.scenario === "startup-view-retry")
        throw new Error("Fixture list check failed");
      if (this.scenario === "startup-view-delayed") {
        document.documentElement.dataset.startupQueryPending = "true";
        await new Promise<void>((resolve) => {
          window.addEventListener(
            "capture:release-startup-query",
            () => resolve(),
            { once: true }
          );
        });
        delete document.documentElement.dataset.startupQueryPending;
        signal.throwIfAborted();
      }
    }
    await this.requireIndex();
    const ids = this.topic(id).members.map((m) => m.id);
    if (id === "observations" && this.scenario === "topic-matches") {
      ids.push(
        "water",
        ...this.article("garden").annotations.map((annotation) => annotation.id)
      );
    }
    return this.filter(
      [
        ...this.data.articles
          .filter((article) => !article.isTrashed)
          .map((a) => this.project(a)),
        ...this.annotations(),
      ].filter((a) => ids.includes(a.id)),
      filter
    );
  };
  listSites: Platform["listSites"] = async () => {
    await this.requireIndex();
    return [
      ...new Set(this.data.articles.map((a) => new URL(a.url).hostname)),
    ].map((hostname) => ({
      __kind: "site",
      id: hostname,
      title: hostname,
      ...this.collectionCounts(
        this.data.articles
          .filter((a) => new URL(a.url).hostname === hostname)
          .map((a) => a.id)
      ),
    }));
  };
  listSiteEntries: Platform["listSiteEntries"] = async (
    _signal,
    hostname,
    filter
  ) => {
    await this.requireIndex();
    return this.filter(
      this.data.articles
        .filter((a) => new URL(a.url).hostname === hostname)
        .map((a) => this.project(a)),
      filter
    ) as Entry[];
  };
  private referencing(reference: { topicId?: string; tagId?: string }) {
    return this.smartFolders.filter(
      (folder) =>
        folder.criteria.topicIds.includes(reference.topicId ?? "") ||
        folder.criteria.tagIds.includes(reference.tagId ?? "")
    );
  }
  private requireImpact(
    reference: { topicId?: string; tagId?: string },
    shown: string[]
  ) {
    const affected = this.referencing(reference).map((folder) => folder.id);
    if (JSON.stringify(affected.sort()) !== JSON.stringify([...shown].sort()))
      throw {
        code: "smart-folder:impact-changed",
        message: "The affected Smart Folders changed. Review them again.",
      };
  }
  /** Mirrors the native step before retirement: remove the Tag, or replace it once. */
  private retireTagInSmartFolders(losing: string, survivor?: string) {
    for (const folder of this.smartFolders) {
      const ids = folder.criteria.tagIds;
      const position = ids.indexOf(losing);
      if (position < 0) continue;
      ids.splice(position, 1);
      if (survivor && !ids.includes(survivor))
        ids.splice(position, 0, survivor);
    }
    this.emit("onSmartFoldersChanged", undefined);
  }
  // The capture merge always keeps the destination identity.
  previewTagMerge: Platform["previewTagMerge"] = async (sourceId) => sourceId;
  listSmartFolders: Platform["listSmartFolders"] = async () =>
    structuredClone(this.smartFolders);
  listSmartFoldersReferencing: Platform["listSmartFoldersReferencing"] = async (
    reference
  ) => structuredClone(this.referencing(reference));
  editSmartFolder: Platform["editSmartFolder"] = async (edit) => {
    if (await this.isLibraryReadOnly())
      throw {
        code: "library:read-only",
        message: "This library is read-only.",
      };
    if (edit.action === "delete") {
      const without = (nodes: FavoriteNode[]): FavoriteNode[] =>
        nodes.flatMap((node): FavoriteNode[] => {
          if (node.type === "group")
            return [{ ...node, children: without(node.children) }];
          return node.type === "smart-folder" && node.id === edit.id
            ? []
            : [node];
        });
      this.favorites = without(this.favorites);
      this.smartFolders = this.smartFolders.filter(
        (folder) => folder.id !== edit.id
      );
    } else if (edit.action === "create") {
      this.smartFolders.push(structuredClone(edit.folder));
      this.favorites.push({ type: "smart-folder", id: edit.folder.id });
    } else {
      this.smartFolders = this.smartFolders.map((folder) =>
        folder.id === edit.folder.id ? structuredClone(edit.folder) : folder
      );
    }
    if (edit.action !== "save")
      this.emit("onFavoriteChanged", {
        target: {
          type: "smart-folder",
          id: edit.action === "delete" ? edit.id : edit.folder.id,
        },
        favorited: edit.action === "create",
      });
    this.emit("onSmartFoldersChanged", undefined);
  };
  evaluateSmartFolder: Platform["evaluateSmartFolder"] = async (
    _signal,
    id,
    includeEntities
  ) => {
    await this.requireIndex();
    const folder = this.smartFolders.find((value) => value.id === id);
    if (!folder)
      throw {
        code: "smart-folder:not-found",
        message: "This Smart Folder is unavailable.",
      };
    const criteria = { ...EMPTY_CRITERIA, ...folder.criteria };
    const some = <T>(values: T[], test: (value: T) => boolean, match: string) =>
      !values.length ||
      (match === "any" ? values.some(test) : values.every(test));
    const topics = criteria.topicIds.map((topicId) =>
      this.data.topics.find((topic) => topic.id === topicId)
    );
    if (
      topics.some((topic) => !topic) ||
      criteria.tagIds.some(
        (tagId) => !this.data.tags.some((tag) => tag.id === tagId)
      )
    )
      throw {
        code: "smart-folder:missing-criteria",
        message: "Some saved Topics or Tags are unavailable.",
      };
    const matches = (memberId: string, unread: boolean, color: string | null) =>
      (!criteria.readStatus || unread === (criteria.readStatus === "unread")) &&
      (!criteria.colors.length || criteria.colors.includes(color ?? "")) &&
      some(
        topics,
        (topic) => topic!.members.some((member) => member.id === memberId),
        criteria.topicMatch
      ) &&
      some(
        criteria.tagIds,
        (tagId) => !!this.data.assignments[memberId]?.includes(tagId),
        criteria.tagMatch
      );
    const entities: ListEntity[] = [
      ...this.data.articles
        .filter((article) =>
          matches(article.id, !!article.isUnread, article.color)
        )
        .map((article) => this.project(article)),
      ...this.annotations().filter((annotation) =>
        matches(annotation.id, false, annotation.color)
      ),
    ];
    return structuredClone({
      entryCount: entities.filter((entity) => "isUnread" in entity).length,
      unreadCount: entities.filter(
        (entity) => "isUnread" in entity && entity.isUnread
      ).length,
      savedCount: entities.filter((entity) => entity.isSaved).length,
      entities: includeEntities ? entities : [],
    });
  };
  onSmartFoldersChanged: Platform["onSmartFoldersChanged"] = (callback) =>
    this.subscribe("onSmartFoldersChanged", callback);
  listFavorites: Platform["listFavorites"] = async () =>
    structuredClone(this.favorites);
  setFavorite: Platform["setFavorite"] = async (
    target,
    favorited,
    placement
  ) => {
    if (await this.isLibraryReadOnly()) {
      throw {
        code: "library:read-only",
        message: "This library is read-only.",
      };
    }
    if (
      this.scenario === "favorite-destination-retry" &&
      target.type === "feed" &&
      this.refuseNextFavorite
    ) {
      this.refuseNextFavorite = false;
      throw {
        code: "favorites:invalid-store",
        message: "Could not save Favorites.",
        detail: "Capture fixture",
      };
    }
    const found = findFavoritePosition(this.favorites, target);
    if (found && favorited && !placement?.moveExisting) return;
    const parent = placement?.parent;
    const group =
      parent &&
      findFavoritePosition(this.favorites, { type: "group", id: parent });
    const destination = group ? group.siblings[group.index] : undefined;
    if (favorited && parent && destination?.type !== "group") {
      throw {
        code: "favorites:destination-unavailable",
        message:
          "This favorite folder is no longer available. Choose another location.",
      };
    }
    const siblings =
      destination?.type === "group" ? destination.children : this.favorites;
    if (favorited ? found?.siblings === siblings : !found) return;
    if (found) found.siblings.splice(found.index, 1);
    if (favorited) siblings.push(structuredClone(target));
    this.emit("onFavoriteChanged", { target, favorited });
  };
  listFavoriteEntries: Platform["listFavoriteEntries"] = async () =>
    this.data.articles
      .filter((article) => !article.isTrashed)
      .map((a) => this.project(a))
      .filter((a) => a.isFavorite);
  readTagStatus: Platform["readTagStatus"] = async () => ({
    tags: structuredClone(this.data.tags),
    renaming: [],
    deleting: [],
    merging: [],
  });
  createTag: Platform["createTag"] = async (name) => {
    const tag = {
      id: `capture-tag-${++this.sequence}`,
      title: name,
      __kind: "tag" as const,
    };
    this.data.tags.push(tag);
    this.emit("onTagCreated", tag);
    return structuredClone(tag);
  };
  /** Stands in for choosing a file in the native save dialog. */
  exportTaggedArticles: Platform["exportTaggedArticles"] = async (tagId) => {
    const found = this.data.articles.some((article) =>
      this.data.assignments[article.id]?.includes(tagId)
    );
    this.emit("onBookmarksExported", {
      error: found
        ? null
        : {
            code: "bookmark:no-tagged-articles",
            message: "No articles have this tag, so no file was saved.",
            detail: "",
          },
    });
  };
  readAnnotationTags: Platform["readAnnotationTags"] = async (
    _signal,
    entryId,
    annotationId
  ) => {
    if (!this.article(entryId).annotations.some((a) => a.id === annotationId))
      throw new Error("Annotation unavailable");
    return [...(this.data.assignments[annotationId] ?? [])];
  };
  setAnnotationTag: Platform["setAnnotationTag"] = async (
    entryId,
    annotationId,
    tagId,
    assigned
  ) => {
    await this.readAnnotationTags(
      new AbortController().signal,
      entryId,
      annotationId
    );
    const ids = (this.data.assignments[annotationId] ?? []).filter(
      (id) => id !== tagId
    );
    if (assigned) ids.push(tagId);
    this.data.assignments[annotationId] = ids;
    const change = { entryId, annotationId, tagId, assigned };
    this.emit("onAnnotationTagsChanged", change);
    this.changed();
    return change;
  };
  onAnnotationTagsChanged: Platform["onAnnotationTagsChanged"] = (callback) =>
    this.subscribe("onAnnotationTagsChanged", callback);
  readEntryTags: Platform["readEntryTags"] = async (_signal, id) => [
    ...(this.data.assignments[id] ?? []),
  ];
  setEntryTag: Platform["setEntryTag"] = async (entryId, tagId, assigned) => {
    this.article(entryId);
    if (
      entryId === capturePdf.id &&
      this.scenario === "pdf-bookmarks" &&
      this.failPdfTagWrite
    ) {
      this.failPdfTagWrite = false;
      throw new Error("Fixture could not save the tag assignment");
    }
    const ids = (this.data.assignments[entryId] ?? []).filter(
      (id) => id !== tagId
    );
    if (assigned) ids.push(tagId);
    this.data.assignments[entryId] = ids;
    const change = { entryId, tagId, assigned };
    this.emit("onEntryTagsChanged", change);
    this.changed();
    return change;
  };
  listTagEntities: Platform["listTagEntities"] = async (
    signal,
    ids,
    filter
  ) => {
    const entities = await this.listAllEntities(signal, filter ?? "unread");
    return entities.filter((entity) =>
      ids.every((id) => entity.tagIds?.includes(id))
    );
  };
  countTagUnread: Platform["countTagUnread"] = async (signal, ids) => {
    const entities = await this.listAllEntities(signal, "unread");
    return entities.filter((entity) =>
      ids.every((id) => this.data.assignments[entity.id]?.includes(id))
    ).length;
  };
  countTags: Platform["countTags"] = async (signal) => {
    const unread = await this.listAllEntities(signal, "unread");
    const saved = await this.listAllEntities(signal, "saved");
    const count = (entities: ListEntity[], id: string) =>
      entities.filter((entity) =>
        this.data.assignments[entity.id]?.includes(id)
      ).length;
    const all = await this.listAllEntities(signal, "all");
    return this.data.tags.map(({ id }) => ({
      id,
      entryCount: all.filter(
        (entity) =>
          "isUnread" in entity && this.data.assignments[entity.id]?.includes(id)
      ).length,
      unreadCount: count(unread, id),
      savedCount: count(saved, id),
    }));
  };
  renameTag: Platform["renameTag"] = async (id, name) => {
    const tag = this.data.tags.find((t) => t.id === id);
    if (!tag) return this.unsupported("Unknown tag");
    // Mirrors the native rename, which refuses a name another tag has.
    if (
      this.data.tags.some(
        (other) =>
          other.id !== id &&
          tagNameComparison(other.title) === tagNameComparison(name)
      )
    )
      throw {
        code: "tags:collision",
        message: "A tag with this name already exists.",
        detail: "",
      };
    tag.title = name;
    const snapshot = await this.readTagStatus(new AbortController().signal);
    this.emit("onTagsChanged", snapshot);
    return snapshot;
  };
  deleteTag: Platform["deleteTag"] = async (id, smartFolderIds) => {
    this.requireImpact({ tagId: id }, smartFolderIds);
    this.retireTagInSmartFolders(id);
    this.data.tags = this.data.tags.filter((t) => t.id !== id);
    Object.keys(this.data.assignments).forEach((key) => {
      this.data.assignments[key] = this.data.assignments[key].filter(
        (t) => t !== id
      );
    });
    const snapshot = await this.readTagStatus(new AbortController().signal);
    this.emit("onTagsChanged", snapshot);
    this.changed();
    return snapshot;
  };
  getTheme: Platform["getTheme"] = async () => this.theme;
  // Capture mode keeps the app's own accent so screenshots stay deterministic.
  getSystemAccent: Platform["getSystemAccent"] = async () => null;
  setTheme: Platform["setTheme"] = async (theme) => {
    this.theme = theme;
    if (this.scenario === "sidebar-height") {
      const fixture = createSidebarHeightFixtures();
      this.data.topics.push(...fixture.topics);
      this.favorites = fixture.favorites;
    }
    if (["refresh-failure", "refresh-all-fail"].includes(this.scenario ?? "")) {
      this.data.feeds.push({
        ...this.data.feeds[0],
        id: "workshop",
        title: "Workshop",
        url: additionalFeedUrl,
        members: [],
      });
    }
    if (this.scenario === "refresh-many-failures") {
      for (let i = 1; i < 14; i++)
        this.data.feeds.push({
          ...this.data.feeds[0],
          id: `failed-${i}`,
          title: `Additional feed ${i}`,
          url: `https://feed-${i}.example/feed.xml`,
          members: [],
        });
    }
    this.emit("onThemeChangedFromSettings", theme);
  };
  setCollectionFilterMenu: Platform["setCollectionFilterMenu"] = async (
    value
  ) => {
    this.collectionFilterMenu = value;
  };
  onCollectionFilterSelected: Platform["onCollectionFilterSelected"] = (
    callback
  ) => this.subscribe("onCollectionFilterSelected", callback);
  /** The View menu item that the native menu would show checked. */
  collectionFilterMenu: CollectionFilter = "all";
  /** Chooses a View menu item, as the native menu does. */
  selectCollectionFilterMenu(value: CollectionFilter) {
    this.emit("onCollectionFilterSelected", value);
  }
  getShowSidebar: Platform["getShowSidebar"] = async () => this.sidebar;
  setShowSidebar: Platform["setShowSidebar"] = async (show) => {
    if (this.sidebar === show) return;
    this.sidebar = show;
    this.emit("onShowSidebar", show);
  };
  // Kept in localStorage, so that a test can check the next launch.
  getShowInspector: Platform["getShowInspector"] = async () =>
    globalThis.localStorage?.getItem("capture-show-inspector") !== "false";
  setShowInspector: Platform["setShowInspector"] = async (value) => {
    globalThis.localStorage?.setItem("capture-show-inspector", String(value));
  };
  getXagaColors: Platform["getXagaColors"] = async () => this.xagaColors;
  setXagaColors: Platform["setXagaColors"] = async (value) => {
    this.xagaColors = value;
    this.emit("onXagaColorsChanged", value);
  };
  getHtmlReaderView: Platform["getHtmlReaderView"] = async () => this.view;
  setHtmlReaderView: Platform["setHtmlReaderView"] = async (view) => {
    this.view = view;
    this.emit("onHtmlReaderViewChangedFromSettings", view);
  };
  getHtmlReaderPrefs: Platform["getHtmlReaderPrefs"] = async () => ({
    ...this.prefs,
  });
  setHtmlReaderFontFamily: Platform["setHtmlReaderFontFamily"] = async (
    value
  ) => {
    this.prefs.fontFamily = value;
    this.emit("onHtmlReaderFontFamilyChanged", value);
  };
  setHtmlReaderFontSize: Platform["setHtmlReaderFontSize"] = async (value) => {
    this.prefs.fontSize = value;
    this.emit("onHtmlReaderFontSizeChanged", value);
  };
  setHtmlReaderLineHeight: Platform["setHtmlReaderLineHeight"] = async (
    value
  ) => {
    this.prefs.lineHeight = value;
    this.emit("onHtmlReaderLineHeightChanged", value);
  };
  getRefreshOnStartup: Platform["getRefreshOnStartup"] = async () =>
    this.refreshOnStartup || this.scenario === "startup-refresh-failure";
  getInlinePdfReader: Platform["getInlinePdfReader"] = async () =>
    !!this.scenario?.startsWith("pdf-bookmarks") &&
    this.scenario !== "pdf-bookmarks-external";
  getPublisherJavascriptAllowed: Platform["getPublisherJavascriptAllowed"] =
    async () => this.publisherJavascriptAllowed;
  setPublisherJavascriptAllowed: Platform["setPublisherJavascriptAllowed"] =
    async (value) => {
      this.publisherJavascriptAllowed = value;
    };

  getIndexedDbAllowed: Platform["getIndexedDbAllowed"] = async () =>
    this.indexedDbAllowed;
  setIndexedDbAllowed: Platform["setIndexedDbAllowed"] = async (value) => {
    this.indexedDbAllowed = value;
  };

  getPersistMainWindowView: Platform["getPersistMainWindowView"] = async () =>
    this.persistMainWindowView;

  setPersistMainWindowView: Platform["setPersistMainWindowView"] = async (
    value
  ) => {
    this.persistMainWindowView = value;
  };

  getEasyPrivacyEnabled: Platform["getEasyPrivacyEnabled"] = async () =>
    this.easyPrivacyEnabled;

  setEasyPrivacyEnabled: Platform["setEasyPrivacyEnabled"] = async (value) => {
    this.easyPrivacyEnabled = value;
  };
  private remoteImagesAllowed = false;
  private saveArticleImages = false;
  getRemoteImagesAllowed: Platform["getRemoteImagesAllowed"] = async () =>
    this.remoteImagesAllowed;
  setRemoteImagesAllowed: Platform["setRemoteImagesAllowed"] = async (
    value
  ) => {
    this.remoteImagesAllowed = value;
  };
  getLoadRemoteImage: Platform["getLoadRemoteImage"] = async () =>
    this.saveArticleImages;
  getFetchSettings: Platform["getFetchSettings"] = async () =>
    structuredClone(this.fetchSettings);
  setFetchSetting: Platform["setFetchSetting"] = async (change) => {
    if (
      this.scenario === "settings-save-failure" &&
      this.settingsAttempts++ === 0
    )
      throw {
        code: "settings:busy",
        message: "Another Xaga instance is busy. Please try again.",
        detail: "Synthetic settings refusal",
      };
    this.fetchSettings = {
      ...this.fetchSettings,
      [change.setting]: change.value,
    };
  };
  getImportMaxBytes: Platform["getImportMaxBytes"] = async () =>
    this.importMaxBytes;
  getAllowedDomains: Platform["getAllowedDomains"] = async () => [];
  onError: Platform["onError"] = (callback) =>
    this.subscribe("onError", callback);
  onWindowCloseRequested: Platform["onWindowCloseRequested"] = (callback) =>
    this.subscribe("onWindowCloseRequested", callback);
  openFileDialog: Platform["openFileDialog"] = async () =>
    this.unsupported("Library selection");
  openUrl: Platform["openUrl"] = async () =>
    this.unsupported("Opening external links");
  setLibrary: Platform["setLibrary"] = async () =>
    this.unsupported("Library selection");
  listCopiedLibraries: Platform["listCopiedLibraries"] = async () =>
    this.scenario === "copied-libraries"
      ? [
          { name: "Capture library", isOpen: true, contents: "library" },
          { name: "New folder", isOpen: false, contents: "empty" },
          {
            name: "Old library",
            isOpen: false,
            contents: "unsupported_library",
          },
          { name: "Photos", isOpen: false, contents: "other" },
          { name: "Recipes", isOpen: false, contents: "library" },
        ]
      : [];
  onLibrarySwitching: Platform["onLibrarySwitching"] = (callback) =>
    this.subscribe("onLibrarySwitching", callback);
  refreshAllFeeds: Platform["refreshAllFeeds"] = async (signal) => {
    // The slow scenario holds a refresh open long enough to inspect it. As with
    // the Tauri platform, aborting the signal rejects the request.
    await new Promise<void>((resolve, reject) => {
      const timer = setTimeout(
        resolve,
        this.scenario === "refresh-slow" ? 3000 : 100
      );
      signal.addEventListener(
        "abort",
        () => {
          clearTimeout(timer);
          reject(signal.reason);
        },
        { once: true }
      );
    });
    this.refreshAttempts += 1;
    if (this.scenario === "refresh-refused")
      throw {
        code: "library:read-only",
        message: "This library is read-only.",
        detail: "Synthetic refusal",
      };
    const failures =
      this.refreshAttempts === 1 &&
      [
        "refresh-failure",
        "startup-refresh-failure",
        "refresh-all-fail",
        "refresh-many-failures",
      ].includes(this.scenario ?? "")
        ? this.data.feeds
            .filter(
              (_feed, index) =>
                this.scenario === "refresh-all-fail" ||
                this.scenario === "refresh-many-failures" ||
                index === 0
            )
            .map((feed) => ({
              id: feed.id,
              title: feed.title,
              code: "feed:http" as const,
              message: "Couldn't reach this feed.",
            }))
        : [];
    const feeds =
      this.scenario === "refresh-all-fail" && failures.length
        ? []
        : this.data.feeds.filter(
            (feed) => !failures.some((failure) => failure.id === feed.id)
          );
    feeds.forEach((feed) => this.emit("onFeedRefreshed", feed));
    this.emit("onFeedsRefreshed", undefined);
    return { feeds, failures };
  };
  openStoredPdf: Platform["openStoredPdf"] = async (url, entryId) => {
    const signal = new AbortController().signal;
    const pdf = entryId
      ? await this.readStoredPdfById(signal, entryId)
      : await this.readStoredPdf(signal, url);
    if (!pdf) {
      this.unsupported("Opening PDFs");
    }
  };
  readStoredPdf: Platform["readStoredPdf"] = async (_signal, url) => {
    if (!this.scenario?.startsWith("pdf-bookmarks")) return null;
    if (url === captureLegacyPdfUrl) return { pdfBase64: capturePdfBase64() };
    if (
      url === capturePdf.url &&
      this.data.articles.some((entry) => entry.id === capturePdf.id)
    ) {
      return { pdfBase64: capturePdfBase64(), pdfEntryId: capturePdf.id };
    }
    return null;
  };
  readStoredPdfById: Platform["readStoredPdfById"] = async (signal, id) => {
    const article = this.data.articles.find((entry) => entry.id === id);
    return article ? this.readStoredPdf(signal, article.url) : null;
  };
  loadArticle: Platform["loadArticle"] = async (signal, url) => {
    if (this.scenario === "article-load") {
      await new Promise<void>((resolve) => {
        window.addEventListener(
          "capture:finish-article-load",
          () => resolve(),
          { once: true }
        );
      });
      signal.throwIfAborted();
      return {
        mimeType: "text/html",
        article: {
          title: this.data.articles.find((entry) => entry.url === url)!.title!,
          markdown: "Downloaded article body.",
          favicon: null,
          imageData: {},
        },
      };
    }
    if (this.hasMissingBody && url === this.article("garden").url) {
      // Long enough for the reading pane to show that a download is running.
      await new Promise((resolve) => setTimeout(resolve, 300));
      if (this.failsNextDownload) {
        this.failsNextDownload = false;
        throw new Error("Fixture download failure");
      }
      return {
        mimeType: "text/html",
        article: {
          title: this.article("garden").title,
          markdown: "Downloaded garden body.",
          favicon: null,
          imageData: {},
        },
      };
    }
    if (
      this.scenario === "reading-time" &&
      url === this.article("garden").url
    ) {
      return {
        mimeType: "text/html",
        article: {
          title: "A garden for every season",
          markdown: "Refreshed garden notes. ".repeat(100).trim(),
          favicon: null,
          imageData: {},
        },
      };
    }
    if (!this.scenario?.startsWith("pdf-bookmarks") || url !== capturePdf.url)
      return this.unsupported("Downloading articles");
    if (!this.data.articles.some((entry) => entry.id === capturePdf.id))
      this.data.articles.push(structuredClone(capturePdf));
    return {
      mimeType: "application/pdf",
      pdfBase64: capturePdfBase64(),
      pdfEntryId: capturePdf.id,
    };
  };
  createArticle: Platform["createArticle"] = async (signal, article) => {
    if (this.scenario === "article-load") {
      const existing = this.data.articles.find(
        (entry) => entry.url === article.url
      )!;
      return this.saveArticle(signal, {
        ...existing,
        title: article.title,
        content: article.content,
      });
    }
    if (await this.isLibraryReadOnly())
      throw new Error("Fixture library is read-only.");
    if (this.article("garden").isTrashed)
      throw new Error("Fixture article is in Trash.");
    if (this.scenario === "reading-time" || this.hasMissingBody) {
      const garden = this.article("garden");
      if (article.url === garden.url) {
        return this.saveArticle(signal, {
          ...garden,
          title: article.title,
          content: article.content,
        });
      }
    }
    return this.unsupported("Creating articles from URLs");
  };
  // Deterministic related results exercise populated Inspector layout without a model.
  queryByEntity: Platform["queryByEntity"] = async (
    signal,
    id,
    _filter,
    _min,
    _max,
    limit
  ) => {
    signal.throwIfAborted();
    await this.requireIndex();
    if (this.scenario !== "reader-overflow") return [];
    return this.data.articles
      .filter(
        (article) =>
          article.id.startsWith("related-") &&
          !article.isTrashed &&
          article.id !== id
      )
      .slice(0, limit ?? 12)
      .map((article) => ({ ...this.project(article), similarity: 0.9 }));
  };
  // Deterministic title matches exercise Search presentation without a model.
  queryByText: Platform["queryByText"] = async (
    signal,
    text,
    _filter,
    _min,
    _max,
    limit
  ) => {
    signal.throwIfAborted();
    await this.requireIndex();
    const query = text.trim().toLowerCase();
    return [
      ...this.data.articles,
      ...this.annotations(),
      ...this.data.topics,
      ...this.data.feeds,
    ]
      .filter((entity) => query && entity.title.toLowerCase().includes(query))
      .slice(0, limit ?? 100)
      .map((entity) => ({ ...entity, similarity: 1 }));
  };
  searchSimilarTopics: Platform["searchSimilarTopics"] = async (
    signal,
    title,
    summary
  ) => {
    signal.throwIfAborted();
    if (this.scenario === "topic-check-unavailable") {
      throw new Error("Embedding model unavailable");
    }
    if (
      this.scenario === "topic-check-pending" &&
      title === "Everyday discoveries"
    ) {
      await new Promise<void>((resolve) => {
        window.addEventListener(
          "xaga-capture-complete-topic-check",
          () => resolve(),
          {
            once: true,
          }
        );
      });
      window.dispatchEvent(
        new CustomEvent("xaga-capture-topic-check-settled", {
          detail: signal.aborted,
        })
      );
    }
    const draft = [title, summary].map((text) => text.trim().toLowerCase());
    return this.data.topics
      .filter((topic) =>
        [topic.title, topic.summary].some(
          (text) => text && draft.includes(text.trim().toLowerCase())
        )
      )
      .slice(0, 5);
  };
  setImportMaxBytes: Platform["setImportMaxBytes"] = async (value) => {
    this.importMaxBytes = value;
  };
  setRefreshOnStartup: Platform["setRefreshOnStartup"] = async (value) => {
    this.refreshOnStartup = value;
  };
  onOpenLibrary: Platform["onOpenLibrary"] = (callback) =>
    this.subscribe("onOpenLibrary", callback);
  onFeedsImported: Platform["onFeedsImported"] = (callback) =>
    this.subscribe("onFeedsImported", callback);
  onFeedsExported: Platform["onFeedsExported"] = (callback) =>
    this.subscribe("onFeedsExported", callback);
  onBookmarksImported: Platform["onBookmarksImported"] = (callback) => {
    const onStorage = ({ key }: StorageEvent) => {
      if (key === "capture-imports")
        callback({
          result: { added: [], updated: [], failed: 0 },
          error: null,
        });
    };
    window.addEventListener("storage", onStorage);
    return this.subscribe("onBookmarksImported", callback).then(
      (dispose) => () => {
        window.removeEventListener("storage", onStorage);
        dispose();
      }
    );
  };
  onBookmarksExported: Platform["onBookmarksExported"] = (callback) =>
    this.subscribe("onBookmarksExported", callback);
  onFeedRefreshed: Platform["onFeedRefreshed"] = (callback) =>
    this.subscribe("onFeedRefreshed", callback);
  onFeedsRefreshed: Platform["onFeedsRefreshed"] = (callback) =>
    this.subscribe("onFeedsRefreshed", callback);
  onLibraryModeChanged: Platform["onLibraryModeChanged"] = (callback) =>
    this.subscribe("onLibraryModeChanged", callback);
  onUnreadChanged: Platform["onUnreadChanged"] = (callback) =>
    this.subscribe("onUnreadChanged", callback);
  onBookmarkChanged: Platform["onBookmarkChanged"] = (callback) =>
    this.subscribe("onBookmarkChanged", callback);
  onAnnotationChanged: Platform["onAnnotationChanged"] = (callback) =>
    this.subscribe("onAnnotationChanged", callback);
  onAnnotationReplaced: Platform["onAnnotationReplaced"] = (callback) =>
    this.subscribe("onAnnotationReplaced", callback);
  onAnnotationDeleted: Platform["onAnnotationDeleted"] = (callback) =>
    this.subscribe("onAnnotationDeleted", callback);
  onFaviconChanged: Platform["onFaviconChanged"] = (callback) =>
    this.subscribe("onFaviconChanged", callback);
  onEmbeddingsChanged: Platform["onEmbeddingsChanged"] = (callback) =>
    this.subscribe("onEmbeddingsChanged", callback);
  onSetTheme: Platform["onSetTheme"] = (callback) =>
    this.subscribe("onSetTheme", callback);
  onShowSidebar: Platform["onShowSidebar"] = (callback) =>
    this.subscribe("onShowSidebar", callback);
  onLoaderClosed: Platform["onLoaderClosed"] = (callback) =>
    this.subscribe("onLoaderClosed", callback);
  onFind: Platform["onFind"] = (callback) => this.subscribe("onFind", callback);
  onHistoryNavigate: Platform["onHistoryNavigate"] = (callback) =>
    this.subscribe("onHistoryNavigate", callback);
  onFavoriteMenuSelected: Platform["onFavoriteMenuSelected"] = (callback) =>
    this.subscribe("onFavoriteMenuSelected", callback);
  onShutdown: Platform["onShutdown"] = (callback) =>
    this.subscribe("onShutdown", callback);
  onClearHistory: Platform["onClearHistory"] = (callback) =>
    this.subscribe("onClearHistory", callback);
  clearWebviewHistory: Platform["clearWebviewHistory"] = async () =>
    this.unsupported("Clearing native browser history");
  setAllowedDomains: Platform["setAllowedDomains"] = async () =>
    this.unsupported("Privacy settings");
  onHtmlReaderView: Platform["onHtmlReaderView"] = (callback) =>
    this.subscribe("onHtmlReaderView", callback);
  onHtmlReaderViewChangedFromSettings: Platform["onHtmlReaderViewChangedFromSettings"] =
    (callback) =>
      this.subscribe("onHtmlReaderViewChangedFromSettings", callback);
  onEntryTagsChanged: Platform["onEntryTagsChanged"] = (callback) =>
    this.subscribe("onEntryTagsChanged", callback);
  mergeTags: Platform["mergeTags"] = async (
    sourceId,
    destinationId,
    losingId,
    smartFolderIds
  ) => {
    if (losingId !== (await this.previewTagMerge(sourceId, destinationId)))
      throw { code: "tags:impact-changed", message: "Review the merge again." };
    this.requireImpact({ tagId: losingId }, smartFolderIds);
    const destination = this.data.tags.find((tag) => tag.id === destinationId);
    if (
      !destination ||
      sourceId === destinationId ||
      !this.data.tags.some((tag) => tag.id === sourceId)
    )
      return this.unsupported("Unknown tag merge");
    this.retireTagInSmartFolders(sourceId, destinationId);
    Object.keys(this.data.assignments).forEach((id) => {
      this.data.assignments[id] = [
        ...new Set(
          this.data.assignments[id].map((tag) =>
            tag === sourceId ? destinationId : tag
          )
        ),
      ];
    });
    this.data.tags = this.data.tags.filter((tag) => tag.id !== sourceId);
    // Mirrors the native merge: one favorite on the survivor, in the destination's place.
    const source = findFavoritePosition(this.favorites, {
      type: "tag",
      id: sourceId,
    });
    const target = findFavoritePosition(this.favorites, {
      type: "tag",
      id: destinationId,
    });
    if (target) {
      target.siblings[target.index] = { type: "tag", id: destinationId };
      if (source) source.siblings.splice(source.index, 1);
    } else if (source) {
      source.siblings[source.index] = { type: "tag", id: destinationId };
    }
    const snapshot = await this.readTagStatus(new AbortController().signal);
    this.emit("onTagsChanged", {
      ...snapshot,
      merging: [
        {
          sourceId,
          destinationId,
          survivorId: destinationId,
          destinationName: destination.title,
        },
      ],
    });
    this.emit("onTagsChanged", snapshot);
    this.changed();
    return snapshot;
  };
  onTagsChanged: Platform["onTagsChanged"] = (callback) =>
    this.subscribe("onTagsChanged", callback);
  onTagCreated: Platform["onTagCreated"] = (callback) =>
    this.subscribe("onTagCreated", callback);
  organizeFavorites: Platform["organizeFavorites"] = async (edit) => {
    const invalid = (): never => {
      throw { code: "app:error", message: "Invalid favorite group edit." };
    };
    if (await this.isLibraryReadOnly()) invalid();
    const favorites = structuredClone(this.favorites);
    const container = (parent: string | null): FavoriteNode[] => {
      if (parent === null) return favorites;
      const position = findFavoritePosition(favorites, {
        type: "group",
        id: parent,
      });
      const node = position?.siblings[position.index];
      if (node?.type !== "group") return invalid();
      return node.children;
    };
    if (edit.action === "createGroup") {
      container(edit.parent).push({
        type: "group",
        id: edit.id,
        title: edit.title.trim(),
        children: [],
      });
    } else {
      const reference =
        edit.action === "move"
          ? edit.node
          : { type: "group" as const, id: edit.id };
      const position = findFavoritePosition(favorites, reference);
      if (!position) return invalid();
      const node = position.siblings[position.index];
      if (edit.action === "renameGroup") {
        if (node.type !== "group") return invalid();
        node.title = edit.title.trim();
      } else {
        position.siblings.splice(position.index, 1);
        if (edit.action === "deleteGroup") {
          if (node.type !== "group") return invalid();
          position.siblings.splice(position.index, 0, ...node.children);
        } else container(edit.parent).push(node);
      }
    }
    const groups = new Set<string>();
    const targets = new Set<string>();
    const validate = (nodes: FavoriteNode[], depth = 0) => {
      if (depth > 24) invalid();
      for (const node of nodes) {
        if (node.type === "group") {
          if (!node.id || !node.title.trim() || groups.has(node.id)) invalid();
          groups.add(node.id);
          validate(node.children, depth + 1);
        } else {
          const key = favoriteKey(node);
          if (targets.has(key)) invalid();
          targets.add(key);
        }
      }
    };
    validate(favorites);
    if (edit.action !== "move" || edit.node.type === "group") {
      let editedGroup: string | undefined;
      if (edit.action === "createGroup" || edit.action === "renameGroup") {
        editedGroup = edit.id;
      } else if (edit.action === "move" && edit.node.type === "group") {
        editedGroup = edit.node.id;
      }
      const previous = groupPaths(this.favorites);
      const firstAtPath = new Map<string, string>();
      for (const [id, titles] of groupPaths(favorites)) {
        const path = JSON.stringify(titles);
        const first = firstAtPath.get(path);
        if (
          first !== undefined &&
          (JSON.stringify(previous.get(first)) !==
            JSON.stringify(previous.get(id)) ||
            editedGroup === first ||
            editedGroup === id)
        ) {
          const displayPath = titles
            .map((title) => JSON.stringify(title))
            .join(" / ");
          throw {
            code: "favorites:duplicate-group-path",
            message: `A favorite folder already uses the path ${displayPath}.`,
            detail: "duplicate favorite group path",
          };
        }
        firstAtPath.set(path, id);
      }
    }
    this.favorites = favorites;
    this.emit("onFavoriteChanged", { edit });
  };
  onFavoriteChanged: Platform["onFavoriteChanged"] = (callback) =>
    this.subscribe("onFavoriteChanged", callback);
  setLoadRemoteImage: Platform["setLoadRemoteImage"] = async (value) => {
    this.saveArticleImages = value;
  };
  setInlinePdfReader: Platform["setInlinePdfReader"] = async () =>
    this.unsupported("PDF settings");
  onInlinePdfReaderChanged: Platform["onInlinePdfReaderChanged"] = (callback) =>
    this.subscribe("onInlinePdfReaderChanged", callback);
  onThemeChangedFromSettings: Platform["onThemeChangedFromSettings"] = (
    callback
  ) => this.subscribe("onThemeChangedFromSettings", callback);
  onXagaColorsChanged: Platform["onXagaColorsChanged"] = (callback) =>
    this.subscribe("onXagaColorsChanged", callback);
  onHtmlReaderFontFamilyChanged: Platform["onHtmlReaderFontFamilyChanged"] = (
    callback
  ) => this.subscribe("onHtmlReaderFontFamilyChanged", callback);
  onHtmlReaderFontSizeChanged: Platform["onHtmlReaderFontSizeChanged"] = (
    callback
  ) => this.subscribe("onHtmlReaderFontSizeChanged", callback);
  onHtmlReaderLineHeightChanged: Platform["onHtmlReaderLineHeightChanged"] = (
    callback
  ) => this.subscribe("onHtmlReaderLineHeightChanged", callback);
  onRefreshOnStartupChanged: Platform["onRefreshOnStartupChanged"] = (
    callback
  ) => this.subscribe("onRefreshOnStartupChanged", callback);
}

function groupPaths(nodes: FavoriteNode[]) {
  const paths = new Map<string, string[]>();
  function visit(nodes: FavoriteNode[], parent: string[]) {
    for (const node of nodes) {
      if (node.type === "group") {
        const path = [...parent, node.title.trim()];
        paths.set(node.id, path);
        visit(node.children, path);
      }
    }
  }
  visit(nodes, []);
  return paths;
}

function findFavoritePosition(
  nodes: FavoriteNode[],
  reference: FavoriteNodeRef
): { siblings: FavoriteNode[]; index: number } | undefined {
  for (const [index, node] of nodes.entries()) {
    if (favoriteKey(node) === favoriteKey(reference))
      return { siblings: nodes, index };
    if (node.type === "group") {
      const found = findFavoritePosition(node.children, reference);
      if (found) return found;
    }
  }
}
