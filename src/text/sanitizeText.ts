import DOMPurify from "dompurify";

/** The text that saved HTML shows, for a value that keeps no tags, such as a title. */
export function sanitizeText(html: string): string {
  return (
    DOMPurify.sanitize(html, { ALLOWED_TAGS: [], RETURN_DOM_FRAGMENT: true })
      ?.textContent ?? ""
  );
}
