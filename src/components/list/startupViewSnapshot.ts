import { parse } from "tldts";
import { z } from "zod";
import { getViewState, setViewState } from "../../storage/viewState";
import {
  isEntry,
  isFilter,
  isPartialAnnotation,
  isTopicSort,
  type Filter,
  type ManagedEntity,
  type TopicSort,
} from "../../types";
import { getEntityDate } from "../../utils/formatDate";
import { entityMatchesTextFilter } from "../../utils/mergeAllEntitiesAnnotationChange";

export const maxStartupRows = 100;
const maxTitleLength = 1024;

const id = z.string().min(1);
const row = z.object({
  id,
  articleId: id,
  kind: z.enum(["entry", "annotation"]),
  title: z.string().max(maxTitleLength),
  date: z.iso.datetime().optional(),
  host: z.string().optional(),
  color: z.string().optional(),
  unread: z.boolean().optional(),
  trashed: z.boolean().optional(),
});
const snapshot = z
  .object({
    collection: z.discriminatedUnion("kind", [
      z.object({ kind: z.enum(["all", "trash"]) }),
      z.object({
        kind: z.enum([
          "article",
          "feed",
          "topic",
          "site",
          "smartFolder",
          "history",
        ]),
        id,
      }),
      z.object({ kind: z.literal("tags"), ids: z.array(id) }),
    ]),
    filter: z.custom<Filter>(isFilter).optional(),
    filterPanelOpen: z.boolean().optional(),
    text: z.string(),
    filterTagIds: z.array(id),
    libraryFilter: z
      .object({ tagIds: z.array(id), text: z.string() })
      .optional(),
    topicSort: z.custom<TopicSort>(isTopicSort).optional(),
    historyAfter: z.object({ entryId: id, visitedAt: z.string() }).optional(),
    selection: z
      .object({ articleId: id, annotationId: id.optional() })
      .optional(),
    anchor: id.optional(),
    rows: z.array(row).max(maxStartupRows),
  })
  .refine(({ anchor, rows }) => anchor === rows[0]?.id);

type Snapshot = z.infer<typeof snapshot>;
export type StartupCollection = Snapshot["collection"];

export function summarizeStartupRow(
  entity: ManagedEntity
): z.infer<typeof row> {
  const entry = isEntry(entity) ? entity : undefined;
  const annotation = isPartialAnnotation(entity) ? entity : undefined;
  return {
    id: entity.id,
    articleId: annotation?.reference ?? entity.id,
    kind: annotation ? "annotation" : "entry",
    title: entity.title.slice(0, maxTitleLength),
    date: getEntityDate(entity)?.toISOString(),
    host: entry && (parse(entry.url).domain ?? undefined),
    color: (entry ?? annotation)?.color,
    unread: entry?.isUnread,
    trashed: entry?.isTrashed,
  };
}

export function matchesStartupViewport(
  saved: Snapshot,
  ordered: readonly ManagedEntity[]
): boolean {
  const inView = (entity: ManagedEntity) =>
    !saved.text || entityMatchesTextFilter(entity, saved.text);
  if (!saved.rows.length) return !ordered.some(inView);
  let index = ordered.findIndex(({ id }) => id === saved.anchor);
  if (index < 0) return false;

  // Locate the anchor in the ordered result, then project only the saved window.
  return saved.rows.every((row) => {
    while (index < ordered.length && !inView(ordered[index])) index += 1;
    const entity = ordered[index++];
    if (!entity) return false;
    const fresh = summarizeStartupRow(entity);
    return (
      row.id === fresh.id &&
      row.articleId === fresh.articleId &&
      row.kind === fresh.kind &&
      row.title === fresh.title &&
      row.date === fresh.date &&
      row.host === fresh.host &&
      (row.color || undefined) === (fresh.color || undefined) &&
      !!row.unread === !!fresh.unread &&
      !!row.trashed === !!fresh.trashed
    );
  });
}

function keyForLibrary(path: string) {
  const name = path.split("/").filter(Boolean).at(-1);
  // The containing path disambiguates libraries with the same directory name.
  return name ? JSON.stringify(["startup-list-v1", name, path]) : undefined;
}

export async function readStartupView(path: string) {
  const key = keyForLibrary(path);
  if (!key) return;
  try {
    const result = snapshot.safeParse(await getViewState<unknown>(key));
    if (result.success) return result.data;
  } catch {
    // Storage is optional; an unreadable snapshot is a cache miss.
  }
}

export async function saveStartupView(path: string, value: Snapshot) {
  const key = keyForLibrary(path);
  if (!key) return;
  try {
    await setViewState(key, value);
  } catch {
    // Ordinary browsing continues if the snapshot cannot be saved.
  }
}
