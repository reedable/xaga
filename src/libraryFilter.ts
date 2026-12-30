/** The Tags and words that decide which items every Collection lists. */
export type LibraryFilter = { tagIds: string[]; text: string };

export const emptyLibraryFilter: LibraryFilter = { tagIds: [], text: "" };

export function isLibraryFilterSet({ tagIds, text }: LibraryFilter): boolean {
  return tagIds.length > 0 || !!text.trim();
}

/** The items a library filter matches, and how many each Collection lists. */
export type LibraryMatches = {
  /** Every matching item, whatever its read or Saved state. */
  ids: ReadonlySet<string>;
  all: number;
  feeds: ReadonlyMap<string, number>;
  sites: ReadonlyMap<string, number>;
  topics: ReadonlyMap<string, number>;
  tags: ReadonlyMap<string, number>;
  smartFolders: ReadonlyMap<string, number>;
  /** The folders in Favorites. */
  folders: ReadonlyMap<string, number>;
  /** By History period ID. */
  history: ReadonlyMap<string, number>;
};
