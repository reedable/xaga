import { subscribe } from "../hooks/useEvents";
import type { Platform } from "../platform/Platform";
import { onArticleMoved, onTrashEmptied } from "./trash";

/**
 * Calls `callback` when an article or annotation can gain or lose its Saved state, or
 * leave the library: a bookmark color or article comment, an annotation, a tag
 * assignment or definition, or Trash. Returns a function that stops every subscription.
 */
export function onSavedStateChanged(
  platform: Platform,
  callback: () => void
): () => void {
  const stops = [
    subscribe(() => platform.onBookmarkChanged(callback)),
    subscribe(() => platform.onAnnotationChanged(callback)),
    subscribe(() => platform.onAnnotationReplaced(callback)),
    subscribe(() => platform.onAnnotationRemoved(callback)),
    subscribe(() => platform.onEntryTagsChanged(callback)),
    subscribe(() => platform.onAnnotationTagsChanged(callback)),
    subscribe(() => platform.onTagsChanged(callback)),
    onArticleMoved(callback),
    onTrashEmptied(callback),
  ];
  return () => stops.forEach((stop) => stop());
}
