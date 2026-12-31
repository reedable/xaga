import { Readability } from "@mozilla/readability";
import DOMPurify from "dompurify";
import rehypeParse from "rehype-parse";
import rehypeRemark from "rehype-remark";
import remarkGfm from "remark-gfm";
import remarkStringify from "remark-stringify";
import { unified } from "unified";
import type { ArticleDiagnosticStep } from "../types";

const HEADING_SELECTORS = [
  ...[1, 2, 3, 4, 5, 6].map(
    (n) => `h${n}, [role="heading"][aria-level="${n}"]`
  ),
  '[role="heading"]:not([aria-level])',
];

function extractHeadingTitle(doc: Document): string {
  for (const selector of HEADING_SELECTORS) {
    const text = doc.querySelector(selector)?.textContent?.trim();
    if (text) return text;
  }
  return "Untitled";
}

function extractFavicon(doc: Document, url: string): string | null {
  const links = Array.from(
    doc.querySelectorAll<HTMLLinkElement>('link[rel~="icon"]')
  );
  if (links.length === 0) return null;

  const preferred =
    links.find((l) => l.getAttribute("sizes") === "32x32") ??
    links.find((l) => l.getAttribute("sizes") === "16x16") ??
    links[0];

  const href = preferred.getAttribute("href");
  if (!href) return null;

  try {
    return new URL(href, url).href;
  } catch {
    return null;
  }
}

export async function processEntry(
  url: string,
  html: string,
  phase?: (step: ArticleDiagnosticStep) => void,
  useDeclaredFavicon = true,
  /** `url → data:` for the images the page had downloaded. */
  images: Record<string, string> = {}
): Promise<{
  title: string;
  markdown: string;
  favicon: string | null;
  /** `url → data:` for the downloaded images that survived extraction.
   * The body carries the remote URLs; Rust hashes them, writes files from these
   * bytes, and uses local URLs only for successfully persisted body images. */
  imageData: Record<string, string>;
}> {
  phase?.("parse");
  const parser = new DOMParser();
  const doc = parser.parseFromString(html, "text/html");

  const base = doc.createElement("base");
  base.href = url;
  doc.head.prepend(base);

  // When the loader does not collect icon addresses, the declared URL can
  // identify an already persisted shared icon.
  const favicon = useDeclaredFavicon ? extractFavicon(doc, url) : null;

  for (const img of Array.from(doc.querySelectorAll("img"))) {
    // Readability and Markdown conversion run without a rendering browser.
    // Supply its selected URL as src; never choose a srcset candidate here.
    const selected = img.getAttribute("data-xaga-selected-src");
    if (selected) img.setAttribute("src", selected);
    img.removeAttribute("data-xaga-selected-src");
  }

  phase?.("readability");
  const entry = new Readability(doc).parse();

  if (!entry) {
    throw new Error("Readability could not extract an entry");
  }

  // Return bytes only for the images that extraction kept. The body carries their
  // URLs, which Rust rewrites to `../images/<hash>`.
  phase?.("images");
  const contentDoc = parser.parseFromString(entry.content ?? "", "text/html");
  const imageData: Record<string, string> = {};

  for (const img of Array.from(contentDoc.querySelectorAll("img"))) {
    const src = img.getAttribute("src");
    if (src && Object.hasOwn(images, src)) imageData[src] = images[src];
  }

  const extractedContent = contentDoc.body.innerHTML;

  // Sanitize the content before anything else consumes it — the
  // explicit security boundary for article bodies. See
  // docs/architecture/security/handling_remote_content.md, "Processing," for why
  // this must not be left to the downstream HTML round-trip.
  //
  // ASSUMPTION: neither DOMParser (above) nor Readability ever executes scripts
  // or fires event handlers — both operate on an inert, non-rendered document, so
  // sanitizing the *output* here is sufficient. If that ever stops holding, the
  // untrusted HTML would need to be sanitized *before* it is parsed instead.
  phase?.("sanitize");
  const sanitizedContent = DOMPurify.sanitize(extractedContent);

  phase?.("markdown");
  const file = await unified()
    .use(rehypeParse, { fragment: true })
    .use(rehypeRemark)
    .use(remarkGfm)
    .use(remarkStringify)
    .process(sanitizedContent);

  const readabilityTitle = entry.title?.trim();
  const title = readabilityTitle || extractHeadingTitle(doc);

  return { title, markdown: String(file), favicon, imageData };
}
