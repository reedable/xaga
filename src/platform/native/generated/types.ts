// Generated from Rust by `npm run types:generate`. Do not edit.

export type ArticleView = "summary" | "reader";

export type Reference = { "__kind": "entry", id: string, } | { "__kind": "annotation", id: string, 
/**
 * Containing article, when known, so the annotation can be located.
 */
articleId?: string, } | { "__kind": "note", id: string, };

export type Feed = { id: string, articleView: ArticleView | null, url: string, title: string, createdAt: string, updatedAt: string | null, summary: string | null, isFavorite: boolean, entryCount: number, unreadCount: number, savedCount: number, 
/**
 * The index could not be read, so the unread and Saved counts are unknown.
 */
countPending?: boolean, 
/**
 * The feed's entries, as references (`ManagedCollection<Entry>` membership).
 */
members: Array<Reference>, };

export type MissingPart = "nothing" | "rows" | "vectors";

export type IndexStatus = { "state": "off" } | { "state": "preparing" } | { "state": "not_built" } | { "state": "ready", missing: MissingPart, } | { "state": "failed" };

export type RebuildState = { "state": "idle" } | { "state": "preparing" } | { "state": "rows", done: number, total: number, } | { "state": "vectors", done: number, total: number, } | { "state": "failed" };

export type RebuildEstimate = { 
/**
 * Articles, Topics, and Feeds, including articles in Trash.
 */
records: number, rowSeconds: number, vectorSeconds: number, };

export type Tag = { 
/**
 * @format uuid-v4
 */
id: string, 
/**
 * @minLength 1
 */
name: string, };

export type TagMerge = { 
/**
 * @format uuid-v4
 */
sourceId: string, 
/**
 * @format uuid-v4
 */
destinationId: string, 
/**
 * @format uuid-v4
 */
survivorId: string, destinationName: string, };

export type TagSnapshot = { tags: Array<Tag>, 
/**
 * @elementFormat uuid-v4
 */
renaming: Array<string>, 
/**
 * @elementFormat uuid-v4
 */
deleting: Array<string>, merging: Array<TagMerge>, };

export type EntryTagChange = { entryId: string, 
/**
 * @format uuid-v4
 */
tagId: string, assigned: boolean, };

export type AnnotationTagChange = { entryId: string, annotationId: string, 
/**
 * @format uuid-v4
 */
tagId: string, assigned: boolean, };
