type DocumentConflict = { kind: "entry" | "topic"; id: string };
type Listener = (conflict: DocumentConflict) => void;

const listeners = new Set<Listener>();

export function emitDocumentConflict(conflict: DocumentConflict): void {
  listeners.forEach((listener) => listener(conflict));
}

export function onDocumentConflict(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
