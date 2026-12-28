// What DOMPurify leaves of the HTML that a Feed sends, before Rust saves it.
// `feed_capture_tests.rs` covers what Rust does with the result.
import { expect, it } from "vitest";
import { sanitizeFeedHtml } from "./sanitizeFeedHtml";

type FeedValue =
  | "title"
  | "feedName"
  | "authorName"
  | "summary"
  | "content"
  | "description";

/** Sanitizes one value from a Feed. */
async function sanitize(kind: FeedValue, html: string): Promise<string> {
  const keepsNoTags = ["title", "feedName", "authorName"].includes(kind);
  const { text, html: formatted } = sanitizeFeedHtml(
    keepsNoTags ? { text: [html], html: [] } : { text: [], html: [html] }
  );
  return [...text, ...formatted][0];
}

const SCRIPT = "<script>steal()</script>";
const IMAGE = "<img src=x onerror=steal()>";

it.each<[FeedValue, string, string]>([
  [
    "title",
    `Drawing with &lt;canvas&gt;${IMAGE}`,
    "Drawing with &lt;canvas&gt;",
  ],
  ["title", `Learn <b>shapes</b>${SCRIPT}`, "Learn shapes"],
  ["feedName", `News &lt;local&gt;${IMAGE}`, "News &lt;local&gt;"],
  ["authorName", `Smith &amp; <b>Sons</b>${SCRIPT}`, "Smith &amp; Sons"],
])("a %s keeps its text and no tags: %s", async (kind, html, saved) => {
  expect(await sanitize(kind, html)).toBe(saved);
});

it.each<FeedValue>(["summary", "content", "description"])(
  "a %s keeps its formatting and loses its scripts",
  async (kind) => {
    const frame = '<iframe src="https://example.com"></iframe>';
    const html = `<p onclick="steal()">Learn <b>shapes</b></p>${SCRIPT}${frame}`;
    expect(await sanitize(kind, html)).toBe("<p>Learn <b>shapes</b></p>");
  }
);

it("a title that the publisher did not escape loses its tag", async () => {
  const saved = await sanitize("title", "Using the <canvas> element");
  expect(saved).not.toContain("<");
  expect(saved).toContain("Using the");
});

it.each<FeedValue>(["title", "feedName", "authorName"])(
  "a %s that the publisher escaped is saved as supplied",
  async (kind) => {
    const html = "Using the &lt;canvas&gt; element";
    expect(await sanitize(kind, html)).toBe(html);
  }
);
