// Generated from Rust by `npm run types:generate`. Do not edit.

/** Anything with an identity and a title. */
export type Entity = {
  id: string;
  title: string;
};

/** An entity with an independent managed record and lifecycle. */
export type ManagedEntity = Entity & {
  createdAt: string;
  updatedAt?: string | null;
  /** A short description. */
  summary?: string | null;
  /** ISO-8601 publish date. */
  publishedAt?: string | null;
  /** The date that lists show and sort by, as of now. */
  effectiveAt?: string | null;
};

/** Has an address on the web. */
export type WebResource = ManagedEntity & {
  url: string;
};

/** Can carry the user's own comment. */
export type Commentable = ManagedEntity & {
  comment: string | null;
};

/** Has a body to read, which the user can comment on. */
export type Document = Commentable & {
  content: string;
};

/** Authoritative summary counts, independent of how many members are loaded. */
export type Countable = {
  entryCount: number;
  unreadCount: number;
  savedCount: number;
  /** The index could not be read, so counts that come from it are unknown. */
  countPending?: boolean;
};

/** Can be listed in Favorites. */
export type Favoritable = ManagedEntity & {
  isFavorite: boolean;
};

/** Can be marked with a color: a bookmarked Entry, an Annotation, or a Note. */
export type Colorable = ManagedEntity & {
  color: string | null;
};
