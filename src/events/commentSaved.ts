import type { Article } from "../types";

type Listener = (article: Article, annotationId: string | undefined) => void;
const listeners = new Set<Listener>();

export function emitCommentSaved(article: Article, annotationId?: string) {
  listeners.forEach((listener) => listener(article, annotationId));
}

export function onCommentSaved(listener: Listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
