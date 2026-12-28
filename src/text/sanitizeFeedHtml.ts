import DOMPurify from "dompurify";

/** The HTML of one fetched Feed. `text` holds the values that keep no tags. */
type FeedHtml = { text: string[]; html: string[] };

/** Sanitizes what a Feed sent, before Rust saves it. */
export function sanitizeFeedHtml({ text, html }: FeedHtml): FeedHtml {
  return {
    text: text.map((value) => DOMPurify.sanitize(value, { ALLOWED_TAGS: [] })),
    html: html.map((value) => DOMPurify.sanitize(value)),
  };
}
