import type { Shortcut } from "./types";

export const ALL_ENTITIES: Shortcut = {
  id: "__ALL__",
  title: "All items",
  createdAt: new Date(0).toISOString(),
  entryCount: 0,
  unreadCount: 0,
  savedCount: 0,
  filter: "unread",
};

export const TRASH: Shortcut = {
  ...ALL_ENTITIES,
  id: "__TRASH__",
  title: "Trash",
  filter: "all",
};

export const SHORTCUTS: Shortcut[] = [ALL_ENTITIES, TRASH];
