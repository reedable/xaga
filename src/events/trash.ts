import type { Article } from "../types";

const articleMoved = new EventTarget();
const trashEmptied = new EventTarget();

export function announceArticleMoved(article: Article) {
  articleMoved.dispatchEvent(new CustomEvent("change", { detail: article }));
}

export function onArticleMoved(callback: (article: Article) => void) {
  const listener = (event: Event) =>
    callback((event as CustomEvent<Article>).detail);
  articleMoved.addEventListener("change", listener);
  return () => articleMoved.removeEventListener("change", listener);
}

export function announceTrashEmptied(ids: string[]) {
  trashEmptied.dispatchEvent(new CustomEvent("change", { detail: ids }));
}

export function onTrashEmptied(callback: (ids: string[]) => void) {
  const listener = (event: Event) =>
    callback((event as CustomEvent<string[]>).detail);
  trashEmptied.addEventListener("change", listener);
  return () => trashEmptied.removeEventListener("change", listener);
}
