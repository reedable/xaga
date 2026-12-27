import { isAppError, type AppError } from "../errors";
import { z } from "zod";
import * as generated from "./generated/schemas";
import type {
  Annotation,
  Article,
  Entry,
  Feed,
  ListEntity,
  PartialAnnotation,
  Site,
  Topic,
} from "../../types";

// The payload shapes are generated from Rust. This module adds only what the UI
// needs on top of them: `__kind`, `undefined` in place of null, and UI containers.

type NullsToUndefined<T> = {
  [K in keyof T]: null extends T[K] ? Exclude<T[K], null> | undefined : T[K];
};

const nullsToUndefined = <T extends object>(payload: T) =>
  Object.fromEntries(
    Object.entries(payload).map(([key, value]) => [key, value ?? undefined])
  ) as NullsToUndefined<T>;

const toFeed = (feed: z.infer<typeof generated.feedSchema>): Feed => ({
  ...nullsToUndefined(feed),
  __kind: "feed",
  members: [],
});
export const FeedSchema = generated.feedSchema.transform(toFeed);

const toTopic = (topic: z.infer<typeof generated.topicSchema>): Topic => ({
  ...nullsToUndefined(topic),
  __kind: "topic",
});
export const TopicSchema = generated.topicSchema.transform(toTopic);

export const SimilarTopicsSchema = z
  .array(generated.similarTopicSchema)
  .nullable();

const toEntry = ({
  tags: _tags,
  reference,
  isTrashed,
  effectiveAt,
  ...entry
}: z.infer<typeof generated.entrySchema>): Entry => ({
  ...nullsToUndefined(entry),
  __kind: "entry",
  // Null is a value here: a saved Entry without a resource.
  reference,
  effectiveAt,
  ...(isTrashed && { isTrashed }),
});
export const EntrySchema = generated.entrySchema.transform(toEntry);
export const EntriesSchema = z.array(EntrySchema);

const toAnnotation = ({
  tags: _tags,
  ...annotation
}: z.infer<typeof generated.savedAnnotationSchema>): Annotation => ({
  ...annotation,
  __kind: "annotation",
});

export const ArticleSchema = generated.articleSchema.transform(
  ({ note, content, annotations, favicon, ...entry }): Article => ({
    ...toEntry(entry),
    note: note ?? undefined,
    content,
    annotations: annotations.map(toAnnotation),
    favicon: favicon ?? undefined,
  })
);

const toListEntity = ({
  reference,
  color,
  isUnread,
  isFavorite,
  ...entity
}: z.infer<typeof generated.listEntitySchema>): ListEntity =>
  reference === undefined
    ? {
        ...entity,
        __kind: "entry",
        reference,
        isUnread,
        isFavorite,
        color: color || undefined,
      }
    : { ...entity, __kind: "annotation", reference, color: color ?? "" };
export const ListEntitySchema =
  generated.listEntitySchema.transform(toListEntity);
export const ListEntitiesSchema = z.array(ListEntitySchema);

export const AnnotationReplacementSchema =
  generated.annotationReplacementSchema.extend({ entity: ListEntitySchema });

export const SitesSchema = z.array(
  generated.siteSummarySchema.transform(({ hostname, ...counts }): Site => ({
    ...counts,
    __kind: "site",
    id: hostname,
    title: hostname,
  }))
);

/** An embedding result. Rust sends an annotation in the Entry shape, with its parent's
 * ID and URL and no text or occurrence. */
export const EmbeddedEntitySchema = z.discriminatedUnion("kind", [
  generated.embeddedTopicSchema
    .extend({ kind: z.literal("topic") })
    .transform(({ kind: _kind, similarity, ...topic }) => ({
      ...toTopic(topic),
      similarity,
    })),
  generated.embeddedFeedSchema
    .extend({ kind: z.literal("feed") })
    .transform(({ kind: _kind, similarity, ...feed }) => ({
      ...toFeed(feed),
      similarity,
    })),
  generated.embeddedEntrySchema
    .extend({ kind: z.literal("entry") })
    .transform(({ kind: _kind, similarity, ...entry }) => ({
      ...toEntry(entry),
      similarity,
    })),
  generated.embeddedEntrySchema
    .extend({
      kind: z.literal("annotation"),
      reference: z.string(),
      color: z.string(),
    })
    .transform(
      ({
        kind,
        id,
        title,
        reference,
        color,
        url,
        isSaved,
        createdAt,
        updatedAt,
        similarity,
      }): PartialAnnotation & { updatedAt?: string; similarity: number } => ({
        __kind: kind,
        id,
        title,
        reference,
        color,
        url,
        isSaved,
        createdAt,
        updatedAt: updatedAt ?? undefined,
        similarity,
      })
    ),
]);

export const TagSchema = generated.tagSchema.transform(({ id, name }) => ({
  id,
  title: name,
  __kind: "tag" as const,
}));
export const TagSnapshotSchema = generated.tagSnapshotSchema.extend({
  tags: z.array(TagSchema),
});
export const TagCountsSchema = z.array(generated.tagCountsSchema);

const CollectionMatchesSchema = z
  .array(generated.collectionMatchesSchema)
  .transform((matches) => new Map(matches.map(({ id, count }) => [id, count])));
export const LibraryMatchesSchema = generated.libraryMatchesSchema.extend({
  ids: z.array(z.string()).transform((ids) => new Set(ids)),
  feeds: CollectionMatchesSchema,
  sites: CollectionMatchesSchema,
  topics: CollectionMatchesSchema,
  tags: CollectionMatchesSchema,
  smartFolders: CollectionMatchesSchema,
});

export const AddedFeedSchema = generated.addedFeedSchema.extend({
  feed: FeedSchema,
  entries: EntriesSchema.optional(),
});
export const FeedRefreshOutcomeSchema =
  generated.feedRefreshOutcomeSchema.extend({ feeds: z.array(FeedSchema) });
export const FeedImportOutcomeSchema = generated.feedImportOutcomeSchema.extend(
  {
    result: generated.feedImportResultSchema
      .extend({ added: z.array(FeedSchema) })
      .nullable(),
  }
);
export const EntryFailuresSchema = z.array(generated.entryFailureSchema);
export const BookmarkResultSchema = generated.bookmarkResultSchema.extend({
  entry: EntrySchema,
});

export const VisitedEntriesSchema = z.array(
  generated.visitedEntrySchema
    .extend({ entry: EntrySchema })
    .transform(nullsToUndefined)
);
export const ImportedEntriesSchema = z.array(
  generated.importedEntrySchema.extend({ entry: EntrySchema })
);
export const HistoryNavigationResultSchema =
  generated.navigationResultSchema.transform(nullsToUndefined);
export const SavedHistoryDestinationSchema =
  generated.savedHistoryDestinationSchema.extend({
    route: generated.historyDestinationSchema.transform(nullsToUndefined),
  });

export const SmartFoldersSchema = z.array(generated.smartFolderSchema);
export const SmartFolderEvaluationSchema =
  generated.smartFolderEvaluationSchema.extend({
    entities: ListEntitiesSchema,
  });

export const ErrorConsoleSnapshotSchema =
  generated.errorConsoleSnapshotSchema.transform(({ groups, ...snapshot }) => ({
    ...snapshot,
    groups: groups.map(({ feedFailure, ...group }) => ({
      ...group,
      // The console keeps the code it was given, which may not be a known one.
      feedFailure: feedFailure && {
        ...feedFailure,
        code: isAppError(feedFailure) ? feedFailure.code : "app:error",
      },
    })),
  }));

export function isNativeAppError(error: unknown): error is AppError {
  // The common error shape, plus the optional Feed ID that only `add_feed` sends.
  return generated.addFeedErrorSchema.safeParse(error).success;
}

// Values with no structure of their own, which Rust sends without a payload type.

// read_entry_images returns a positional array aligned with the requested refs:
// a resolved `data:` URI, or null where the reference did not resolve.
export const ReadEntryImagesSchema = z.array(z.string().nullable());
export const TagIdsSchema = z.array(z.uuid({ version: "v4" }));
export const CountSchema = z.number().int().nonnegative();
export const HistoryCountsSchema = z.array(CountSchema);
export const DiagnosticIdSchema = z.string();
