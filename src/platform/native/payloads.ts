import { isAppError, type AppError } from "../errors";
import { z } from "zod";
import { sanitizeText } from "../../text/sanitizeText";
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
import type { FavoriteNode } from "../../favorites";

// The payload shapes are generated from Rust. This module adds only what the UI
// needs on top of them: `__kind` and UI containers. A null means that there is none, and
// an absent key that the value is not known, so neither is turned into the other.
//
// Titles, Feed names, Feed descriptions and everything that the user types are saved as
// untrusted HTML and are sanitized here, once. Sanitizing the result again would remove text
// such as `<canvas>`.

const sanitizeOptional = (html: string | null): string | null =>
  html === null ? null : sanitizeText(html);

const toFeed = (feed: z.infer<typeof generated.feedSchema>): Feed => ({
  ...feed,
  title: sanitizeText(feed.title),
  summary: sanitizeOptional(feed.summary),
  __kind: "feed",
  members: [],
});
export const FeedSchema = generated.feedSchema.transform(toFeed);

const toTopic = (topic: z.infer<typeof generated.topicSchema>): Topic => ({
  ...topic,
  title: sanitizeText(topic.title),
  summary: sanitizeOptional(topic.summary),
  __kind: "topic",
});
export const TopicSchema = generated.topicSchema.transform(toTopic);

export const SimilarTopicsSchema = z
  .array(
    generated.similarTopicSchema.transform((topic) => ({
      ...topic,
      title: sanitizeText(topic.title),
    }))
  )
  .nullable();

const toEntry = ({
  tags: _tags,
  isTrashed,
  ...entry
}: z.infer<typeof generated.entrySchema>): Entry => ({
  ...entry,
  title: sanitizeText(entry.title),
  __kind: "entry",
  ...(isTrashed && { isTrashed }),
});
export const EntrySchema = generated.entrySchema.transform(toEntry);
export const EntriesSchema = z.array(EntrySchema);

const toAnnotation = ({
  tags: _tags,
  ...annotation
}: z.infer<typeof generated.savedAnnotationSchema>): Annotation => ({
  ...annotation,
  title: sanitizeText(annotation.title),
  text: annotation.text.map(sanitizeText),
  comment: sanitizeOptional(annotation.comment),
  __kind: "annotation",
});

export const ArticleSchema = generated.articleSchema.transform(
  ({ comment, content, annotations, favicon, ...entry }): Article => ({
    ...toEntry(entry),
    comment: sanitizeOptional(comment),
    content,
    annotations: annotations.map(toAnnotation),
    favicon,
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
        title: sanitizeText(entity.title),
        __kind: "entry",
        reference,
        isUnread,
        isFavorite,
        color,
      }
    : {
        ...entity,
        title: sanitizeText(entity.title),
        __kind: "annotation",
        reference,
        color: color ?? "",
      };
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
      }): PartialAnnotation & {
        updatedAt: string | null;
        similarity: number;
      } => ({
        __kind: kind,
        id,
        title: sanitizeText(title),
        reference,
        color,
        url,
        isSaved,
        createdAt,
        updatedAt,
        similarity,
      })
    ),
]);

export const TagSchema = generated.tagSchema.transform(({ id, name }) => ({
  id,
  title: sanitizeText(name),
  __kind: "tag" as const,
}));
export const TagSnapshotSchema = generated.tagSnapshotSchema.extend({
  tags: z.array(TagSchema),
  merging: z.array(
    generated.tagMergeSchema.transform((merge) => ({
      ...merge,
      destinationName: sanitizeText(merge.destinationName),
    }))
  ),
});
export const TagCountsSchema = z.array(generated.tagCountsSchema);
export const FolderCountsSchema = z.array(generated.folderCountsSchema);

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
  folders: CollectionMatchesSchema,
});

export const AddedFeedSchema = generated.addedFeedSchema.extend({
  feed: FeedSchema,
  entries: EntriesSchema.optional(),
});
export const FeedRefreshOutcomeSchema =
  generated.feedRefreshOutcomeSchema.extend({
    feeds: z.array(FeedSchema),
    failures: z.array(
      generated.feedRefreshFailureSchema.transform((failure) => ({
        ...failure,
        title: sanitizeText(failure.title),
      }))
    ),
  });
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
  generated.visitedEntrySchema.extend({ entry: EntrySchema })
);
export const ImportedEntriesSchema = z.array(
  generated.importedEntrySchema.extend({ entry: EntrySchema })
);
export const HistoryNavigationResultSchema = generated.navigationResultSchema;
export const SavedHistoryDestinationSchema =
  generated.savedHistoryDestinationSchema;

export const SmartFoldersSchema = z.array(
  generated.smartFolderSchema.transform((folder) => ({
    ...folder,
    name: sanitizeText(folder.name),
  }))
);
export const SmartFolderEvaluationSchema =
  generated.smartFolderEvaluationSchema.extend({
    entities: ListEntitiesSchema,
  });

const toFavoriteNode = (node: FavoriteNode): FavoriteNode =>
  node.type === "group"
    ? {
        ...node,
        title: sanitizeText(node.title),
        children: node.children.map(toFavoriteNode),
      }
    : node;
export const FavoritesSchema = generated.favoritesSchema.extend({
  favorites: z.array(generated.favoriteNodeSchema.transform(toFavoriteNode)),
});

export const ErrorConsoleSnapshotSchema =
  generated.errorConsoleSnapshotSchema.transform(({ groups, ...snapshot }) => ({
    ...snapshot,
    // A failure's title was sanitized before the app sent it to the console.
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
