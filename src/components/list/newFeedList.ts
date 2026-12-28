import { z } from "zod";
import {
  deleteViewState,
  getViewState,
  setViewState,
} from "../../storage/viewState";
import { isEntry, type Entry, type Filter, type ListEntity } from "../../types";
import { mergeTopicAddition } from "../../utils/mergeTopicAddition";

const id = z.string().min(1);
const entry = z.object({
  __kind: z.literal("entry"),
  id,
  title: z.string(),
  url: z.string(),
  createdAt: z.string(),
  effectiveAt: z.string().nullish(),
  updatedAt: z.string().nullish(),
  publishedAt: z.string().nullish(),
  summary: z.string().nullish(),
  // Lists saved by earlier versions name the summary `description`.
  description: z.string().optional(),
  isUnread: z.boolean().optional(),
  isSaved: z.boolean(),
  isTrashed: z.boolean().optional(),
  isFavorite: z.boolean().optional(),
  // Lists saved by versions before 0.33 name `isFavorite` this.
  isPinned: z.boolean().optional(),
  color: z.string().nullable().default(null),
});
const savedList = z.array(
  entry.transform(({ description, isPinned, ...saved }) => ({
    ...saved,
    summary: saved.summary ?? description,
    isFavorite: saved.isFavorite ?? isPinned,
  }))
);

function keyFor(library: string, feedId: string) {
  const name = library.split("/").filter(Boolean).at(-1);
  // The containing path disambiguates libraries with the same directory name.
  return name
    ? JSON.stringify(["new-feed-list-v1", name, library, feedId])
    : undefined;
}

/** Saves the articles Add Feed returned, until the index has all of them. */
export async function saveNewFeedList(
  library: string,
  feedId: string,
  entries: Entry[]
) {
  const key = keyFor(library, feedId);
  if (!key) return;
  try {
    await setViewState(key, entries);
  } catch {
    // Ordinary browsing continues if the articles cannot be saved.
  }
}

/** The saved articles, or nothing when they are missing or unreadable. */
export async function readNewFeedList(library: string, feedId: string) {
  const key = keyFor(library, feedId);
  if (!key) return;
  try {
    const result = savedList.safeParse(await getViewState<unknown>(key));
    if (result.success && result.data.length) return result.data as Entry[];
  } catch {
    // Storage is optional; an unreadable cache is a cache miss.
  }
}

export async function removeNewFeedList(library: string, feedId: string) {
  const key = keyFor(library, feedId);
  if (!key) return;
  try {
    await deleteViewState(key);
  } catch {
    // A cache that cannot be removed is ignored on the next read.
  }
}

/**
 * Combines the saved articles with what the index holds for the feed. An article the
 * index has uses the index's information; one it lacks stays as saved, placed among
 * the index's articles by its saved neighbors. `complete` is true once the index has
 * every saved article.
 */
export function mergeNewFeedList(
  indexed: Entry[],
  saved: Entry[]
): { entries: Entry[]; complete: boolean } {
  const known = new Set(indexed.map(({ id }) => id));
  let entries = indexed;
  let complete = true;
  for (const { id } of saved) {
    if (known.has(id)) continue;
    complete = false;
    entries = mergeTopicAddition(entries, saved, id) as Entry[];
  }
  return { entries, complete };
}

/**
 * Lists a Feed. One added moments ago may not be fully indexed, so its saved
 * articles fill in for the ones the index lacks until it has them all. `library`
 * is absent while indexing is off.
 */
export async function listFeedEntries(
  feedId: string,
  filter: Filter,
  library: string | undefined,
  listEntries: (filter: Filter) => Promise<Entry[]>
): Promise<Entry[]> {
  const saved = library ? await readNewFeedList(library, feedId) : undefined;
  if (library && saved) {
    const { entries, complete } = mergeNewFeedList(
      (await listEntries("all")).filter(isEntry),
      saved
    );
    if (!complete)
      return entries.filter((entry) => matchesFilter(entry, filter));
    void removeNewFeedList(library, feedId);
  }
  return listEntries(filter);
}

export function matchesFilter(entity: ListEntity, filter: Filter | undefined) {
  if (filter === "saved") return entity.isSaved === true;
  if (filter === "unread") return isEntry(entity) && !!entity.isUnread;
  return true;
}
