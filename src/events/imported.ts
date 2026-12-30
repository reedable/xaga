const importedCleared = new EventTarget();

export function announceImportedCleared(ids: string[]) {
  importedCleared.dispatchEvent(new CustomEvent("change", { detail: ids }));
}

export function onImportedCleared(callback: (ids: string[]) => void) {
  const listener = (event: Event) =>
    callback((event as CustomEvent<string[]>).detail);
  importedCleared.addEventListener("change", listener);
  return () => importedCleared.removeEventListener("change", listener);
}
