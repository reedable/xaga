import type { Shortcut } from "./types";

export const ALL_ENTITIES: Shortcut = {
  id: "__ALL__",
  title: "All Items",
  createdAt: new Date(0).toISOString(),
  entryCount: 0,
  unreadCount: 0,
  savedCount: 0,
  filter: "all",
};

/** Articles that a bookmark import listed, grouped by import date. */
export const IMPORTED: Shortcut = {
  ...ALL_ENTITIES,
  id: "__IMPORTED__",
  title: "Imported",
};

export const TRASH: Shortcut = {
  ...ALL_ENTITIES,
  id: "__TRASH__",
  title: "Trash",
};

export const SHORTCUTS: Shortcut[] = [ALL_ENTITIES, IMPORTED, TRASH];
