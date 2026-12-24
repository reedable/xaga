// @ts-expect-error jsdom is already the Vitest browser environment dependency,
// but this project intentionally does not ship its optional declaration package.
import { JSDOM } from "jsdom";
import { afterEach, expect, it, vi } from "vitest";
import {
  buildEntryHtml,
  FIND_IN_PAGE,
  FIND_RESULT,
  HIGHLIGHT_CLICKED,
  SCROLL_TO_ANNOTATION,
  SELECTION_CLEARED,
  SELECTION_MADE,
  SET_ACCENT,
  SET_AUTHORS,
  type HtmlReaderStyle,
  type SerializedAnnotation,
} from "./buildEntryHtml";

vi.mock("@reedable/lliwio-css/index.css?inline", () => ({ default: "" }));

const style: HtmlReaderStyle = {
  themeMode: "light",
  palette: { xaga: true },
  fontFamily: "system",
  fontSize: 16,
  lineHeight: 1.5,
};

const openDoms: JSDOM[] = [];

async function render(
  body: string,
  title: string,
  annotations: SerializedAnnotation[] = []
) {
  const dom = new JSDOM(buildEntryHtml(body, title, style, annotations), {
    pretendToBeVisual: true,
    runScripts: "dangerously",
  });
  openDoms.push(dom);
  await new Promise<void>((resolve) => {
    if (dom.window.document.readyState === "complete") resolve();
    else dom.window.addEventListener("load", () => resolve(), { once: true });
  });
  return dom;
}

afterEach(() => {
  while (openDoms.length) openDoms.pop()?.window.close();
});

it("emits the Xaga reader's bounded compact-title treatment", () => {
  const html = buildEntryHtml("<p>Body</p>", "Title", style);
  const compact = html.replace(/\s+/g, " ");

  expect(compact).toContain(".xaga-reader-title { display: block;");
  expect(compact).toContain("max-height: round(up, 20vh, 1lh);");
  expect(compact).toContain("overflow-y: hidden;");
  expect(compact).toContain(
    "@media (prefers-reduced-motion: no-preference) and (height > 20rem) { position: sticky; top: 0; }"
  );
  expect(compact).toContain("animation-name: header__h1--scale;");
  expect(compact).toContain("animation-timeline: scroll(nearest);");
  expect(compact).toContain("border-top-color: var(--accent);");
  // The spacer reserves the same progress-rule height as the heading.
  expect(compact).toContain(
    "body>header>.xaga-reader-heading>h1::after, body>header>h1[aria-hidden]::after { border-top: 2px solid transparent; content: ''; display: block; height: 3px; }"
  );
  expect(compact).toContain(
    "body>header>h1[aria-hidden] { display: none; @media (prefers-reduced-motion: no-preference) and (height > 20rem) { display: block;"
  );
  // The header makes no box, so the sticky heading inside it is positioned
  // against the whole document rather than only the header's own extent.
  expect(compact).toContain("body>header { display: contents; }");
});

it.each([
  {
    fontFamily: "system" as const,
    expectedOverride: null,
  },
  {
    fontFamily: "serif" as const,
    expectedOverride: "var(--lliw-typography__font-family--serif)",
  },
  {
    fontFamily: "sans-serif" as const,
    expectedOverride: "var(--lliw-typography__font-family--sans-serif)",
  },
  {
    fontFamily: "monospace" as const,
    expectedOverride: "var(--lliw-typography__font-family--monospace)",
  },
])(
  "delegates the $fontFamily reader category to lliwio",
  ({ fontFamily, expectedOverride }) => {
    const html = buildEntryHtml("<p>Body</p>", "Title", {
      ...style,
      fontFamily,
    });
    if (expectedOverride) {
      expect(html).toMatch(
        new RegExp(
          `color-scheme: light;\\s*--lliw-typography__font-family: ${expectedOverride.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")};`
        )
      );
    } else {
      expect(html).toMatch(
        /color-scheme: light;\s*--lliw-typography__font-size:/
      );
    }
  }
);

it("lists the enabled palette layers on the article document", () => {
  const html = (xaga: boolean) =>
    buildEntryHtml("<p>Body</p>", "Title", { ...style, palette: { xaga } });
  expect(html(true)).toContain('data-palette="macos xaga"');
  expect(html(false)).toContain('data-palette="macos"');
});

it("preserves reader size, rhythm, and theme overrides", () => {
  const html = buildEntryHtml("<p>Body</p>", "Title", {
    themeMode: "dark",
    palette: { xaga: true },
    fontFamily: "system",
    fontSize: 14,
    lineHeight: 2,
  });

  expect(html).toContain("color-scheme: dark;");
  expect(html).toContain("--lliw-typography__font-size: 14px;");
  expect(html).toContain("--lliw-typography__rhythm-unit: 28px;");
});

it("renders the escaped canonical title in the header before the article", async () => {
  const dom = await render("<p>Body</p>", '<img src=x onerror="bad"> & title');
  const { document } = dom.window;

  expect(document.body.children[0]?.tagName).toBe("HEADER");
  expect(document.body.children[1]?.tagName).toBe("ARTICLE");
  const header = document.body.children[0]!;
  expect(header.children[0]?.matches(".xaga-reader-heading")).toBe(true);
  expect(header.children[1]?.matches("h1[aria-hidden=true]")).toBe(true);
  expect(
    document.querySelector("header > .xaga-reader-heading > h1")?.textContent
  ).toBe('<img src=x onerror="bad"> & title');
  expect(document.querySelector("h1[aria-hidden]")?.textContent).toBe(
    '<img src=x onerror="bad"> & title'
  );
  expect(document.querySelector("header img")).toBeNull();
  expect(document.querySelector("h1[aria-hidden] img")).toBeNull();
});

it("applies and clears the system accent without replacing the document", async () => {
  const dom = await render("<p>Body</p>", "Title");
  const { document } = dom.window;
  const article = document.querySelector("article");
  const send = (accent: string | null) =>
    dom.window.dispatchEvent(
      new dom.window.MessageEvent("message", {
        data: { type: SET_ACCENT, accent },
      })
    );

  send("#953d96");
  expect(document.documentElement.style.getPropertyValue("--accent")).toBe(
    "#953d96"
  );
  send(null);
  expect(document.documentElement.style.getPropertyValue("--accent")).toBe("");
  expect(document.querySelector("article")).toBe(article);
});

it("adds late author names once, as text, without replacing the document", async () => {
  const dom = await render("<p>Body</p>", "Title");
  const { document } = dom.window;
  const article = document.querySelector("article");
  const send = (credit: string) =>
    dom.window.dispatchEvent(
      new dom.window.MessageEvent("message", {
        data: { type: SET_AUTHORS, credit },
      })
    );
  const bylines = () => document.querySelectorAll(".xaga-reader-byline");

  send("");
  expect(bylines()).toHaveLength(0);
  send("By <b>Jane</b>");
  send("By <b>Jane</b>");
  expect(bylines()).toHaveLength(1);
  expect(bylines()[0]!.textContent).toBe("By <b>Jane</b>");
  expect(bylines()[0]!.children).toHaveLength(0);
  expect(document.querySelector("article")).toBe(article);
});

it("restores annotation occurrences only within the article", async () => {
  const annotation: SerializedAnnotation = {
    id: "saved",
    text: ["Repeated"],
    occurrence: [1],
    color: "yellow",
    note: null,
  };
  const dom = await render("<p>Repeated and Repeated</p>", "Repeated", [
    annotation,
  ]);
  const { document } = dom.window;

  expect(document.querySelector("header mark")).toBeNull();
  expect(document.querySelector("article")?.innerHTML).toContain(
    'Repeated and <mark data-ann-id="saved"'
  );
  expect(document.querySelector("article mark")?.textContent).toBe("Repeated");
});

it("excludes aria-hidden title spacers from find results", async () => {
  const dom = await render("<p>Body</p>", "Needle");
  const postMessage = vi
    .spyOn(dom.window, "postMessage")
    .mockImplementation(() => {});
  dom.window.HTMLElement.prototype.scrollIntoView = vi.fn();

  dom.window.dispatchEvent(
    new dom.window.MessageEvent("message", {
      data: { type: FIND_IN_PAGE, query: "Needle" },
    })
  );

  expect(postMessage).toHaveBeenCalledWith(
    { type: FIND_RESULT, total: 1, current: 1 },
    "*"
  );
  expect(dom.window.document.querySelector("h1[aria-hidden] mark")).toBeNull();
});

it("keeps restored annotation clicking and scrolling functional", async () => {
  const annotation: SerializedAnnotation = {
    id: "saved",
    text: ["Target"],
    occurrence: [0],
    color: "yellow",
    note: "Note",
  };
  const dom = await render("<p>Target</p>", "Title", [annotation]);
  const mark = dom.window.document.querySelector("article mark") as HTMLElement;
  expect(mark).toBeTruthy();
  const postMessage = vi
    .spyOn(dom.window, "postMessage")
    .mockImplementation(() => {});
  const scrollIntoView = vi.fn();
  mark.scrollIntoView = scrollIntoView;

  mark.click();
  expect(postMessage).toHaveBeenCalledWith(
    expect.objectContaining({
      type: HIGHLIGHT_CLICKED,
      annotationId: "saved",
      text: "Target",
    }),
    "*"
  );

  dom.window.dispatchEvent(
    new dom.window.MessageEvent("message", {
      data: { type: SCROLL_TO_ANNOTATION, annotationId: "saved" },
    })
  );
  expect(scrollIntoView).toHaveBeenCalledWith({
    block: "center",
    behavior: "smooth",
  });
});

it.each(["header", "cross-boundary"])(
  "refuses %s annotation selections",
  async (selection) => {
    const dom = await render("<p>Body text</p>", "Header text");
    const { document } = dom.window;
    const postMessage = vi
      .spyOn(dom.window, "postMessage")
      .mockImplementation(() => {});
    const headerText = document.querySelector(
      "header h1 .xaga-reader-title"
    )?.firstChild;
    const bodyText = document.querySelector("article p")?.firstChild;
    expect(headerText).toBeTruthy();
    expect(bodyText).toBeTruthy();

    const range = document.createRange();
    range.setStart(headerText!, 0);
    if (selection === "header") range.setEnd(headerText!, 6);
    else range.setEnd(bodyText!, 4);
    dom.window.getSelection()?.removeAllRanges();
    dom.window.getSelection()?.addRange(range);
    document.dispatchEvent(
      new dom.window.MouseEvent("mouseup", { bubbles: true })
    );
    await new Promise((resolve) => dom.window.setTimeout(resolve, 20));

    expect(postMessage).toHaveBeenCalledWith({ type: SELECTION_CLEARED }, "*");
    expect(postMessage).not.toHaveBeenCalledWith(
      expect.objectContaining({ type: SELECTION_MADE }),
      "*"
    );
  }
);

it("calculates a new selection occurrence within article text only", async () => {
  const dom = await render("<p>Repeated and Repeated</p>", "Repeated");
  const { document } = dom.window;
  const postMessage = vi
    .spyOn(dom.window, "postMessage")
    .mockImplementation(() => {});
  const bodyText = document.querySelector("article p")?.firstChild;
  expect(bodyText).toBeTruthy();

  const range = document.createRange();
  range.setStart(bodyText!, 13);
  range.setEnd(bodyText!, 21);
  range.getBoundingClientRect = () => new dom.window.DOMRect(0, 0, 10, 10);
  dom.window.getSelection()?.removeAllRanges();
  dom.window.getSelection()?.addRange(range);
  document.dispatchEvent(
    new dom.window.MouseEvent("mouseup", { bubbles: true })
  );
  await new Promise((resolve) => dom.window.setTimeout(resolve, 20));

  expect(postMessage).toHaveBeenCalledWith(
    expect.objectContaining({
      type: SELECTION_MADE,
      texts: ["Repeated"],
      occurrences: [1],
    }),
    "*"
  );
});
