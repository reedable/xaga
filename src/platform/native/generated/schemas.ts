// Generated from types.ts by `npm run types:generate`. Do not edit.
import { z } from "zod";
import { type FavoriteNode } from "./types";

export const articleViewSchema = z.union([z.literal("summary"), z.literal("reader")]);

export const referenceSchema = z.union([z.object({
        "__kind": z.literal("entry"),
        id: z.string()
    }), z.object({
        "__kind": z.literal("annotation"),
        id: z.string(),
        articleId: z.string().optional()
    }), z.object({
        "__kind": z.literal("note"),
        id: z.string()
    })]);

export const kindSchema = z.union([z.literal("entry"), z.literal("annotation"), z.literal("topic"), z.literal("feed"), z.literal("note")]);

export const feedSchema = z.object({
    id: z.string(),
    articleView: articleViewSchema.nullable(),
    url: z.string(),
    title: z.string(),
    createdAt: z.string(),
    updatedAt: z.string().nullable(),
    summary: z.string().nullable(),
    isFavorite: z.boolean(),
    entryCount: z.number(),
    unreadCount: z.number(),
    savedCount: z.number(),
    countPending: z.boolean().optional(),
    members: z.array(referenceSchema)
});

export const topicSchema = z.object({
    id: z.string(),
    title: z.string(),
    createdAt: z.string(),
    updatedAt: z.string().nullable(),
    summary: z.string().nullable(),
    threshold: z.number().nullable(),
    isFavorite: z.boolean(),
    entryCount: z.number(),
    unreadCount: z.number(),
    savedCount: z.number(),
    countPending: z.boolean().optional(),
    members: z.array(referenceSchema)
});

export const entrySchema = z.object({
    isSaved: z.boolean(),
    tags: z.array(z.string()).optional(),
    tagIds: z.array(z.string()).optional(),
    reference: z.string().optional().nullable(),
    id: z.string(),
    url: z.string(),
    title: z.string(),
    createdAt: z.string(),
    publishedAt: z.string().nullable(),
    updatedAt: z.string().nullable(),
    summary: z.string().nullable(),
    isUnread: z.boolean(),
    isTrashed: z.boolean(),
    isFavorite: z.boolean(),
    color: z.string().nullable(),
    effectiveAt: z.string().nullable()
});

export const annotationSchema = z.object({
    tagIds: z.array(z.string()).optional(),
    tags: z.array(z.string()).optional(),
    id: z.string(),
    title: z.string(),
    reference: z.string(),
    text: z.array(z.string()),
    occurrence: z.array(z.number()),
    color: z.string(),
    comment: z.string().nullable(),
    createdAt: z.string()
});

export const savedAnnotationSchema = z.object({
    isSaved: z.boolean(),
    tagIds: z.array(z.string()).optional(),
    tags: z.array(z.string()).optional(),
    id: z.string(),
    title: z.string(),
    reference: z.string(),
    text: z.array(z.string()),
    occurrence: z.array(z.number()),
    color: z.string(),
    comment: z.string().nullable(),
    createdAt: z.string()
});

export const articleSchema = z.object({
    comment: z.string().nullable(),
    content: z.string(),
    annotations: z.array(savedAnnotationSchema),
    favicon: z.string().nullable(),
    isSaved: z.boolean(),
    tags: z.array(z.string()).optional(),
    tagIds: z.array(z.string()).optional(),
    reference: z.string().optional().nullable(),
    id: z.string(),
    url: z.string(),
    title: z.string(),
    createdAt: z.string(),
    publishedAt: z.string().nullable(),
    updatedAt: z.string().nullable(),
    summary: z.string().nullable(),
    isUnread: z.boolean(),
    isTrashed: z.boolean(),
    isFavorite: z.boolean(),
    color: z.string().nullable(),
    effectiveAt: z.string().nullable()
});

export const listEntitySchema = z.object({
    isSaved: z.boolean(),
    tagIds: z.array(z.string()),
    id: z.string(),
    title: z.string(),
    createdAt: z.string(),
    url: z.string(),
    isUnread: z.boolean(),
    isFavorite: z.boolean(),
    reference: z.string().optional(),
    color: z.string().nullable(),
    effectiveAt: z.string().nullable()
});

export const annotationReplacementSchema = z.object({
    oldId: z.string(),
    entity: listEntitySchema
});

export const siteSummarySchema = z.object({
    hostname: z.string(),
    entryCount: z.int().min(0),
    unreadCount: z.int().min(0),
    savedCount: z.int().min(0)
});

export const embeddedTopicSchema = z.object({
    kind: kindSchema,
    similarity: z.number(),
    id: z.string(),
    title: z.string(),
    createdAt: z.string(),
    updatedAt: z.string().nullable(),
    summary: z.string().nullable(),
    threshold: z.number().nullable(),
    isFavorite: z.boolean(),
    entryCount: z.number(),
    unreadCount: z.number(),
    savedCount: z.number(),
    countPending: z.boolean().optional(),
    members: z.array(referenceSchema)
});

export const embeddedFeedSchema = z.object({
    kind: kindSchema,
    similarity: z.number(),
    id: z.string(),
    articleView: articleViewSchema.nullable(),
    url: z.string(),
    title: z.string(),
    createdAt: z.string(),
    updatedAt: z.string().nullable(),
    summary: z.string().nullable(),
    isFavorite: z.boolean(),
    entryCount: z.number(),
    unreadCount: z.number(),
    savedCount: z.number(),
    countPending: z.boolean().optional(),
    members: z.array(referenceSchema)
});

export const embeddedEntrySchema = z.object({
    kind: kindSchema,
    similarity: z.number(),
    isSaved: z.boolean(),
    tags: z.array(z.string()).optional(),
    tagIds: z.array(z.string()).optional(),
    reference: z.string().optional().nullable(),
    id: z.string(),
    url: z.string(),
    title: z.string(),
    createdAt: z.string(),
    publishedAt: z.string().nullable(),
    updatedAt: z.string().nullable(),
    summary: z.string().nullable(),
    isUnread: z.boolean(),
    isTrashed: z.boolean(),
    isFavorite: z.boolean(),
    color: z.string().nullable(),
    effectiveAt: z.string().nullable()
});

export const similarTopicSchema = z.object({
    id: z.string(),
    title: z.string()
});

export const allEntitiesCountsSchema = z.object({
    entryCount: z.int().min(0),
    unreadCount: z.int().min(0),
    savedCount: z.int().min(0)
});

export const tagCountsSchema = z.object({
    id: z.string(),
    entryCount: z.int().min(0),
    unreadCount: z.int().min(0),
    savedCount: z.int().min(0)
});

export const folderCountsSchema = z.object({
    id: z.string(),
    entryCount: z.int().min(0),
    unreadCount: z.int().min(0),
    savedCount: z.int().min(0)
});

export const collectionMatchesSchema = z.object({
    id: z.string(),
    count: z.number()
});

export const libraryMatchesSchema = z.object({
    ids: z.array(z.string()),
    all: z.number(),
    feeds: z.array(collectionMatchesSchema),
    sites: z.array(collectionMatchesSchema),
    topics: z.array(collectionMatchesSchema),
    tags: z.array(collectionMatchesSchema),
    smartFolders: z.array(collectionMatchesSchema),
    folders: z.array(collectionMatchesSchema),
    history: z.array(z.number())
});

export const favoriteTargetSchema = z.union([z.object({
        "type": z.literal("entry"),
        id: z.string()
    }), z.object({
        "type": z.literal("feed"),
        id: z.string()
    }), z.object({
        "type": z.literal("topic"),
        id: z.string()
    }), z.object({
        "type": z.literal("site"),
        hostname: z.string()
    }), z.object({
        "type": z.literal("smart-folder"),
        id: z.string()
    }), z.object({
        "type": z.literal("tag"),
        id: z.string()
    }), z.object({
        "type": z.literal("history"),
        id: z.string()
    })]);

export const favoriteNodeSchema: z.ZodSchema<FavoriteNode> = z.lazy(() => z.union([z.object({
        "type": z.literal("group"),
        id: z.string(),
        title: z.string(),
        children: z.array(favoriteNodeSchema)
    }), favoriteTargetSchema]));

export const favoritesSchema = z.object({
    favorites: z.array(favoriteNodeSchema)
});

export const favoriteStatusChangeSchema = z.object({
    target: favoriteTargetSchema,
    favorited: z.boolean()
});

export const favoriteNodeRefSchema = z.union([z.object({
        "type": z.literal("group"),
        id: z.string()
    }), favoriteTargetSchema]);

export const favoriteEditSchema = z.union([z.object({
        "action": z.literal("createGroup"),
        id: z.string(),
        title: z.string(),
        parent: z.string().nullable()
    }), z.object({
        "action": z.literal("renameGroup"),
        id: z.string(),
        title: z.string()
    }), z.object({
        "action": z.literal("deleteGroup"),
        id: z.string()
    }), z.object({
        "action": z.literal("move"),
        node: favoriteNodeRefSchema,
        parent: z.string().nullable()
    })]);

export const smartFolderSchema = z.object({
    id: z.string(),
    name: z.string(),
    criteria: z.object({
        topicIds: z.array(z.string()),
        tagIds: z.array(z.string()),
        topicMatch: z.union([z.literal("all"), z.literal("any")]),
        tagMatch: z.union([z.literal("all"), z.literal("any")]),
        readStatus: z.union([z.literal("read"), z.literal("unread")]).nullable(),
        colors: z.array(z.string())
    })
});

export const smartFolderEvaluationSchema = z.object({
    entryCount: z.int().min(0),
    unreadCount: z.int().min(0),
    savedCount: z.int().min(0),
    entities: z.array(listEntitySchema),
    topicNames: z.record(z.string(), z.string()),
    tagNames: z.record(z.string(), z.string())
});

export const historyDestinationSchema = z.object({
    entryId: z.string().nullable(),
    annotationId: z.string().nullable(),
    openingFeedId: z.string().nullable(),
    collectionId: z.string().nullable(),
    isFavorite: z.boolean().nullable(),
    tagIds: z.array(z.string()).nullable(),
    articleView: articleViewSchema.nullable(),
    openedFromHistory: z.boolean()
});

export const savedHistoryDestinationSchema = z.object({
    index: z.int().min(1),
    route: historyDestinationSchema,
    url: z.string().nullable()
});

export const navigationPositionSchema = z.object({
    current: z.int().min(0),
    last: z.int().min(0)
});

export const navigationResultSchema = z.object({
    visitedAt: z.string().nullable(),
    current: z.int().min(0),
    last: z.int().min(0)
});

export const visitedEntrySchema = z.object({
    entry: entrySchema,
    visitedAt: z.string(),
    articleView: articleViewSchema.nullable()
});

export const importedEntrySchema = z.object({
    entry: entrySchema,
    importedAt: z.string()
});

export const embeddingStartupStateSchema = z.union([z.literal("loading"), z.literal("awaiting_library_choice"), z.literal("missing"), z.literal("disabled"), z.literal("downloading"), z.literal("validating"), z.literal("installing"), z.literal("download_failed"), z.literal("download_busy"), z.literal("initializing"), z.literal("invalid_removed"), z.literal("invalid_busy"), z.literal("invalid_retained"), z.literal("invalid_replaced"), z.literal("available"), z.literal("unavailable")]);

export const embeddingStartupStatusSchema = z.object({
    state: z.union([z.literal("loading"), z.literal("awaiting_library_choice"), z.literal("missing"), z.literal("disabled"), z.literal("downloading"), z.literal("validating"), z.literal("installing"), z.literal("download_failed"), z.literal("download_busy"), z.literal("initializing"), z.literal("invalid_removed"), z.literal("invalid_busy"), z.literal("invalid_retained"), z.literal("invalid_replaced"), z.literal("available"), z.literal("unavailable")]),
    filename: z.string().nullable(),
    bytesReceived: z.number(),
    totalBytes: z.number().nullable(),
    error: z.string().nullable(),
    diagnosticId: z.string().nullable()
});

export const libraryReadOnlyCauseSchema = z.union([z.literal("older"), z.literal("newer"), z.literal("unversioned"), z.literal("pending_upgrade"), z.literal("pending_other_version"), z.literal("invalid_metadata"), z.literal("lock_unavailable")]);

export const libraryStatusSchema = z.object({
    path: z.string(),
    appVersion: z.string(),
    storedVersion: z.string().nullable(),
    pendingTarget: z.string().nullable(),
    readOnlyCause: libraryReadOnlyCauseSchema.nullable(),
    metadataError: z.string().nullable(),
    openBlocked: z.boolean()
});

export const copiedLibraryContentsSchema = z.union([z.literal("library"), z.literal("unsupported_library"), z.literal("empty"), z.literal("other")]);

export const copiedLibrarySchema = z.object({
    name: z.string(),
    isOpen: z.boolean(),
    contents: copiedLibraryContentsSchema
});

export const upgradePhaseSchema = z.union([z.literal("backing_up"), z.literal("preparing"), z.literal("converting"), z.literal("finishing")]);

export const upgradeProgressSchema = z.object({
    phase: z.union([z.literal("backing_up"), z.literal("preparing"), z.literal("converting"), z.literal("finishing")]),
    converted: z.number(),
    unchanged: z.number(),
    reconciled: z.number()
});

export const upgradeReportSchema = z.object({
    converted: z.number(),
    unchanged: z.number(),
    reconciled: z.number(),
    skipped: z.array(z.string()),
    errors: z.array(z.string())
});

export const libraryUpgradeSchema = z.union([z.object({
        "state": z.literal("idle")
    }), z.object({
        "state": z.literal("running"),
        progress: upgradeProgressSchema.nullable()
    }), z.object({
        "state": z.literal("failed"),
        message: z.string(),
        errors: z.array(z.string()),
        readError: z.string().nullable()
    }), z.object({
        "state": z.literal("succeeded"),
        report: upgradeReportSchema,
        restarting: z.boolean(),
        readError: z.string().nullable()
    })]);

export const missingPartSchema = z.union([z.literal("nothing"), z.literal("rows"), z.literal("vectors")]);

export const indexStatusSchema = z.union([z.object({
        "state": z.literal("off")
    }), z.object({
        "state": z.literal("preparing")
    }), z.object({
        "state": z.literal("not_built")
    }), z.object({
        "state": z.literal("ready"),
        missing: missingPartSchema
    }), z.object({
        "state": z.literal("failed")
    })]);

export const rebuildStateSchema = z.union([z.object({
        "state": z.literal("idle")
    }), z.object({
        "state": z.literal("preparing")
    }), z.object({
        "state": z.literal("rows"),
        done: z.number(),
        total: z.number()
    }), z.object({
        "state": z.literal("vectors"),
        done: z.number(),
        total: z.number()
    }), z.object({
        "state": z.literal("failed")
    })]);

export const rebuildEstimateSchema = z.object({
    records: z.number(),
    rowSeconds: z.number(),
    vectorSeconds: z.number()
});

export const tagSchema = z.object({
    id: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    name: z.string().min(1)
});

export const tagMergeSchema = z.object({
    sourceId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    destinationId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    survivorId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    destinationName: z.string()
});

export const tagSnapshotSchema = z.object({
    tags: z.array(tagSchema),
    renaming: z.array(z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID")),
    deleting: z.array(z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID")),
    merging: z.array(tagMergeSchema)
});

export const entryTagChangeSchema = z.object({
    entryId: z.string(),
    tagId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    assigned: z.boolean()
});

export const annotationTagChangeSchema = z.object({
    entryId: z.string(),
    annotationId: z.string(),
    tagId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    assigned: z.boolean()
});

export const errorCodeSchema = z.union([z.literal("annotation:not-found"), z.literal("app:error"), z.literal("app:unavailable-on-ios"), z.literal("article:indexed-db-policy"), z.literal("article:processing"), z.literal("article:too-many-redirects"), z.literal("article:unsupported-download"), z.literal("bookmark:export-incomplete"), z.literal("bookmark:invalid-url"), z.literal("bookmark:io"), z.literal("bookmark:no-saved-articles"), z.literal("bookmark:no-tagged-articles"), z.literal("command:unauthorized"), z.literal("embeddings:arrow"), z.literal("embeddings:io"), z.literal("embeddings:json"), z.literal("embeddings:lancedb"), z.literal("embeddings:model"), z.literal("embeddings:model-download"), z.literal("embeddings:parse"), z.literal("embeddings:tokenize"), z.literal("entity:io"), z.literal("entry:color-change-requires-replace"), z.literal("entry:external-edit"), z.literal("entry:in-trash"), z.literal("entry:invalid-color"), z.literal("entry:invalid-id"), z.literal("entry:invalid-url"), z.literal("entry:io"), z.literal("entry:malformed"), z.literal("entry:not-found"), z.literal("entry:restore-conflict"), z.literal("entry:too-large"), z.literal("favorites:destination-unavailable"), z.literal("favorites:duplicate-group-path"), z.literal("favorites:invalid-store"), z.literal("feed:atom-parse"), z.literal("feed:body-too-large"), z.literal("feed:http"), z.literal("feed:http-blocked"), z.literal("feed:invalid-url"), z.literal("feed:io"), z.literal("feed:missing-self-link"), z.literal("feed:not-found"), z.literal("feed:parse"), z.literal("feed:saved-refresh"), z.literal("feed:writer"), z.literal("import:too-large"), z.literal("index:busy"), z.literal("index:incomplete"), z.literal("index:model-unavailable"), z.literal("index:not-built"), z.literal("index:not-deleted"), z.literal("index:not-rebuilt"), z.literal("index:preparing"), z.literal("index:unavailable"), z.literal("library:busy"), z.literal("library:indexing-disabled"), z.literal("library:read-only"), z.literal("library:unsupported"), z.literal("proxy:bad-request"), z.literal("proxy:blocked"), z.literal("proxy:dns"), z.literal("settings:busy"), z.literal("settings:invalid-fetch-setting"), z.literal("settings:invalid-import-limit"), z.literal("settings:stale-view"), z.literal("smart-folder:impact-changed"), z.literal("smart-folder:invalid"), z.literal("smart-folder:missing-criteria"), z.literal("smart-folder:not-found"), z.literal("smart-folder:unavailable"), z.literal("tags:busy"), z.literal("tags:collision"), z.literal("tags:deleting"), z.literal("tags:impact-changed"), z.literal("tags:invalid-name"), z.literal("tags:invalid-store"), z.literal("tags:stale"), z.literal("topic:external-edit"), z.literal("topic:io"), z.literal("topic:malformed"), z.literal("topic:not-found"), z.literal("topic:too-large"), z.literal("website-data:remains"), z.literal("writer:closed"), z.literal("writer:library-format"), z.literal("writer:ownership-lost"), z.literal("writer:shutting-down")]);

export const articleDiagnosticOutcomeSchema = z.union([z.literal("started"), z.literal("succeeded"), z.literal("failed"), z.literal("warning"), z.literal("skipped"), z.literal("cancelled")]);

export const downloadDiagnosticSchema = z.object({
    loaderLabel: z.string(),
    sourceUrl: z.string(),
    currentUrl: z.string().nullable(),
    downloadUrl: z.string(),
    destination: z.string().nullable(),
    success: z.boolean().nullable()
});

export const articleDiagnosticSchema = z.object({
    id: z.string(),
    startedAtMs: z.number(),
    mode: z.string(),
    outcome: articleDiagnosticOutcomeSchema.nullable(),
    events: z.array(z.object({
        elapsedMs: z.number(),
        source: z.string(),
        step: z.string(),
        outcome: articleDiagnosticOutcomeSchema,
        code: z.string(),
        detail: z.string(),
        download: downloadDiagnosticSchema.optional()
    })),
    droppedEvents: z.number()
});

export const errorConsoleSnapshotSchema = z.object({
    groups: z.array(z.object({
        id: z.string(),
        count: z.number(),
        firstAt: z.number(),
        lastAt: z.number(),
        truncated: z.boolean(),
        code: z.string(),
        operation: z.string().nullable(),
        target: z.string().nullable(),
        message: z.string(),
        severity: z.union([z.literal("error"), z.literal("warning")]),
        detail: z.string(),
        diagnosticId: z.string().nullable(),
        feedFailure: z.object({
            id: z.string(),
            title: z.string(),
            code: z.string(),
            message: z.string()
        }).nullable()
    })),
    selectedId: z.string().nullable(),
    revision: z.number()
});

export const processorCaptureSchema = z.object({
    useDeclaredFavicon: z.boolean(),
    url: z.string(),
    html: z.string(),
    images: z.record(z.string(), z.string())
});

export const feedHtmlSchema = z.object({
    text: z.array(z.string()),
    html: z.array(z.string())
});

export const processorInputSchema = z.union([z.object({
        "kind": z.literal("article")
    }).and(processorCaptureSchema), z.object({
        "kind": z.literal("feed")
    }).and(feedHtmlSchema)]);

export const processedArticleSchema = z.object({
    title: z.string(),
    markdown: z.string(),
    favicon: z.string().nullable(),
    imageData: z.record(z.string(), z.string())
});

export const loadArticleResultSchema = z.object({
    mimeType: z.string(),
    article: processedArticleSchema.nullable(),
    faviconCandidates: z.array(z.string()),
    pdfBase64: z.string().nullable(),
    pdfEntryId: z.string().optional()
});

export const loaderPageLoadedSchema = z.object({
    url: z.string()
});

export const serializedErrorSchema = z.object({
    diagnosticId: z.string().optional(),
    code: errorCodeSchema,
    message: z.string(),
    detail: z.string()
});

export const collectionFilterSchema = z.union([z.literal("unread"), z.literal("saved"), z.literal("all")]);

export const bookmarkResultSchema = z.object({
    entry: entrySchema,
    indexUpdated: z.boolean()
});

export const entryFailureSchema = z.object({
    id: z.string(),
    error: serializedErrorSchema
});

export const addFeedErrorSchema = z.object({
    savedFeedId: z.string().optional(),
    diagnosticId: z.string().optional(),
    code: errorCodeSchema,
    message: z.string(),
    detail: z.string()
});

export const addedFeedSchema = z.object({
    feed: feedSchema,
    entries: z.array(entrySchema).optional()
});

export const feedRefreshFailureSchema = z.object({
    id: z.string(),
    title: z.string(),
    code: errorCodeSchema,
    message: z.string()
});

export const feedRefreshOutcomeSchema = z.object({
    feeds: z.array(feedSchema),
    failures: z.array(feedRefreshFailureSchema)
});

export const fetchSettingsSchema = z.object({
    refererAllowed: z.boolean(),
    gzipAllowed: z.boolean(),
    httpAllowed: z.boolean(),
    connectNonstandardPortsAllowed: z.boolean(),
    maxRedirects: z.string(),
    loaderTimeoutSecs: z.string(),
    feedTimeoutSecs: z.string(),
    feedMaxBodyBytes: z.string(),
    easyPrivacyRefreshDays: z.string()
});

export const htmlReaderPrefsSchema = z.object({
    fontFamily: z.string(),
    fontSize: z.number(),
    lineHeight: z.number()
});

export const feedImportResultSchema = z.object({
    added: z.array(feedSchema),
    skipped: z.array(z.string()),
    failed: z.number()
});

export const bookmarkImportResultSchema = z.object({
    added: z.array(z.string()),
    updated: z.array(z.string()),
    failed: z.number()
});

export const feedImportOutcomeSchema = z.object({
    result: feedImportResultSchema.nullable(),
    error: serializedErrorSchema.nullable()
});

export const bookmarkImportOutcomeSchema = z.object({
    result: bookmarkImportResultSchema.nullable(),
    error: serializedErrorSchema.nullable()
});

export const exportOutcomeSchema = z.object({
    result: z.null(),
    error: serializedErrorSchema.nullable()
});

export const loaderClosedSchema = z.object({
    loaderUrl: z.string(),
    pageUrl: z.string(),
    samePage: z.boolean(),
    captureId: z.string().nullable(),
    processing: z.boolean(),
    article: processedArticleSchema.nullable(),
    error: serializedErrorSchema.nullable()
});
