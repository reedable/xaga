/** Favicon locations persisted inside the library. */
export function isLocalFaviconReference(value: string | null): boolean {
  return (
    value?.startsWith("../images/") === true ||
    value?.startsWith("../metadata/favicons/") === true
  );
}
