export const COLLECTION_FILTERS = ["all", "unread", "saved"] as const;

/** The one choice that filters the Sidebar's Collections and the ListView's items. */
export type CollectionFilter = (typeof COLLECTION_FILTERS)[number];

/** The count that the Sidebar shows, sorts by, and filters on. */
// "match" counts the items the library filter matches.
export type CountKind = Exclude<CollectionFilter, "all"> | "match";

export function isCollectionFilter(value: unknown): value is CollectionFilter {
  return (COLLECTION_FILTERS as readonly unknown[]).includes(value);
}
