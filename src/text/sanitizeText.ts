import DOMPurify from "dompurify";
import { escapeText } from "./buildEntryHtml";

/** The text that saved HTML shows, for a value that keeps no tags, such as a title. */
export function sanitizeText(html: string): string {
  return (
    DOMPurify.sanitize(html, { ALLOWED_TAGS: [], RETURN_DOM_FRAGMENT: true })
      ?.textContent ?? ""
  );
}

/** What Xaga saves for text that the user typed or selected. `sanitizeText` reverses it. */
export function sanitizeUserText(text: string): string {
  return DOMPurify.sanitize(escapeText(text), { ALLOWED_TAGS: [] });
}
