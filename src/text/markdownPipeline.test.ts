import { describe, expect, it } from "vitest";
import { markdownToHtml, summaryToHtml } from "./markdownPipeline";

// Favorites the render-path security control: untrusted `.md`/feed HTML is parsed
// (rehype-raw) so it renders, then sanitized (DOMPurify) so nothing dangerous
// survives. A regression in either — a dropped DOMPurify call, a dependency
// default change — fails here.
describe("markdownToHtml", () => {
  it("renders markdown", async () => {
    expect(await markdownToHtml("**bold**")).toContain("<strong>bold</strong>");
  });

  it("preserves safe embedded HTML (the feed-summary regression)", async () => {
    const html = await markdownToHtml(
      '<p>Hello <a href="https://x.test/">link</a></p>'
    );
    expect(html).toContain("<p>");
    expect(html).toContain("Hello");
    expect(html).toContain('href="https://x.test/"');
  });

  it("strips <script> tags", async () => {
    const html = await markdownToHtml("<p>ok</p><script>alert(1)</script>");
    expect(html).toContain("ok");
    expect(html).not.toContain("<script");
  });

  it("strips event-handler attributes", async () => {
    const html = await markdownToHtml('<img src="x" onerror="alert(1)">');
    expect(html.toLowerCase()).not.toContain("onerror");
  });

  it("strips javascript: hrefs", async () => {
    const html = await markdownToHtml('<a href="javascript:alert(1)">x</a>');
    expect(html.toLowerCase()).not.toContain("javascript:");
  });
});

describe("markdownToHtml — broken links", () => {
  it.each([
    ["a missing address", "<a>text</a>"],
    ["an empty address", '<a href="">text</a>'],
    ["a bare #", '<a href="#">text</a>'],
    ["a missing section", "[text](#missing)\n\n## Missing"],
    ["an address the sanitizer removes", '<a href="javascript:x">text</a>'],
    ["a malformed section", '<a href="#%E0%A4%A">text</a>'],
  ])("renders %s as text", async (_, markdown) => {
    const html = await markdownToHtml(markdown);
    expect(html).toContain("<span>text</span>");
    expect(html).not.toContain("<a");
  });

  it.each([
    ["an id", '<a href="#here">text</a><h2 id="here">Here</h2>', "#here"],
    ["a named anchor", '<a href="#here">text</a><a name="here"></a>', "#here"],
    [
      "an encoded id",
      '<a href="#caf%C3%A9">text</a><h2 id="café">Café</h2>',
      "#caf%C3%A9",
    ],
    ["a footnote", "text[^1]\n\n[^1]: Note", "#user-content-fn-1"],
    ["another page", "[text](https://x.test/#a)", "https://x.test/#a"],
  ])("keeps a link to %s", async (_, markdown, href) => {
    expect(await markdownToHtml(markdown)).toContain(`href="${href}"`);
  });
});

// Characterization of the remote-fetch channel at the render boundary for
// untrusted stored content. These favorite what the sanitizer does TODAY, including
// the parts that are the finding rather than the fix: a `https:` image
// surviving here is what lets rendered content call home at read time. If
// rendered content is made inert (bytes inlined as data URLs, `https:` dropped
// from `img-src`), the "passes through" cases below are the ones expected to
// flip, deliberately.
describe("markdownToHtml — remote-fetch surface", () => {
  it("passes remote https: image sources through (the open channel)", async () => {
    const html = await markdownToHtml('<img src="https://tracker.test/p.gif">');
    expect(html).toContain('src="https://tracker.test/p.gif"');
  });

  it("preserves data: image sources (inert content is renderable)", async () => {
    const dataUri =
      "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    const html = await markdownToHtml(`<img src="${dataUri}">`);
    expect(html).toContain(dataUri);
  });

  it("preserves data: images written as markdown image syntax", async () => {
    const dataUri =
      "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    const html = await markdownToHtml(`![alt](${dataUri})`);
    expect(html).toContain(dataUri);
    expect(html).toContain("<img");
  });

  it("records whether style attributes survive (background-image channel)", async () => {
    const html = await markdownToHtml(
      '<div style="background-image: url(https://tracker.test/bg.png)">x</div>'
    );
    // The compliance doc asserts this is a second copy of the image channel.
    // Whichever way this lands, it is now favorited rather than assumed.
    expect(html).toMatchInlineSnapshot(
      `"<div style="background-image: url(https://tracker.test/bg.png)">x</div>"`
    );
  });

  it("records whether <iframe> survives (frame-src https: reachability)", async () => {
    const html = await markdownToHtml(
      '<iframe src="https://embed.test/v"></iframe>'
    );
    expect(html).toMatchInlineSnapshot(`""`);
  });

  // The entry-image feature stores `![alt](../images/<id>/<hash>)` in the body
  // and rewrites it to a data: URI at render (inlineEntryImages), AFTER this
  // sanitizer. If DOMPurify ever stripped the relative src, every stored image
  // would silently stop resolving. This favorites that the relative ref survives.
  it("preserves the relative ../images src through sanitization", async () => {
    const relative = await markdownToHtml(
      "![local](../images/a3f2c1d0e9b8/4f2a91c3e0b7)"
    );
    expect(relative).toContain('src="../images/a3f2c1d0e9b8/4f2a91c3e0b7"');
  });
});

describe("summaryToHtml", () => {
  it("keeps structure, links, and images", async () => {
    const html = await summaryToHtml(
      '<h2 id="top">One</h2><p>Learn <b>shapes</b> <a href="https://x.test/">here</a> <a href="#top">up</a> <img src="https://x.test/a.png" alt="A"></p><table><tbody><tr><td>1</td></tr></tbody></table>'
    );
    for (const part of [
      "<b>shapes</b>",
      'href="https://x.test/"',
      'href="#top"',
      'src="https://x.test/a.png"',
      "<td>1</td>",
    ])
      expect(html).toContain(part);
  });

  it.each([
    ["inline styles", '<p style="position:fixed">ok</p>', /style/],
    ["style sheets", "<p>ok</p><style>header{color:red}</style>", /style|red/],
    [
      "style sheets in SVG",
      "<p>ok</p><svg><style>*{color:red}</style></svg>",
      /style|red/,
    ],
    [
      "form controls",
      '<form action="https://x.test"><label>ok</label><input><button>Go</button><select><option>1</option></select><textarea></textarea></form>',
      /<(form|label|input|button|select|option|textarea)/,
    ],
    ["direction overrides", '<bdo dir="rtl">ok</bdo>', /bdo|rtl/],
    ["overlays", "<dialog open>ok</dialog><p popover>ok</p>", /dialog|popover/],
    [
      "the reading pane's classes, data, and IDs",
      '<mark class="xf" data-ann-id="a" data-ann-color="red" id="__xaga_annotations__">ok</mark>',
      /class|data-|__xaga/,
    ],
    ["scripts", '<p onclick="x()">ok</p><script>x()</script>', /onclick|x\(\)/],
  ])("removes %s", async (_, summary, removed) => {
    const html = await summaryToHtml(summary);
    expect(html).toContain("ok");
    expect(html).not.toMatch(removed);
  });

  it("removes hidden characters from text and image descriptions", async () => {
    const html = await summaryToHtml(
      '<p>sha\u200Bpes &#x202E;now</p><img src="https://x.test/a.png" alt="A\u202Eb">'
    );
    expect(html).toContain("shapes now");
    expect(html).toContain('alt="Ab"');
  });

  it("keeps a direction mark that right-to-left text elsewhere needs", async () => {
    const html = await summaryToHtml("<p><b>C++\u200F</b> שלום</p>");
    expect(html).toContain("C++\u200F");
  });

  it("leaves article bodies' own styling alone", async () => {
    expect(await markdownToHtml('<p style="color:red">ok</p>')).toContain(
      "style="
    );
  });
});
