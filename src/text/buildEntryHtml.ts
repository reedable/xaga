import layoutCss from "../layout.css?inline";
import paletteCss from "../palette/index.css?inline";
import { paletteAttribute, type PaletteLayers } from "../palette/layers";
import readerCss from "@reedable/lliwio-css/index.css?inline";
import { type ThemeMode } from "../providers/AppearanceContext";
import { FONT_FAMILY_CSS, type FontFamily } from "../utils/FontFamily";

// Annotation highlight colours for the iframe document.
// These are intentionally kept here rather than imported from colors.module.css
// because the iframe is a separate document and cannot use CSS Modules.
const MARK_COLORS_LIGHT: Record<string, { bg: string; accent: string }> = {
  red: { bg: "rgba(255,80,80,0.35)", accent: "rgba(210,40,40,0.60)" },
  orange: { bg: "rgba(255,150,0,0.40)", accent: "rgba(210,120,0,0.65)" },
  yellow: { bg: "rgba(255,214,0,0.40)", accent: "rgba(255,180,0,0.60)" },
  green: { bg: "rgba(60,190,60,0.35)", accent: "rgba(30,150,30,0.65)" },
  blue: { bg: "rgba(60,130,255,0.35)", accent: "rgba(30,90,220,0.65)" },
  violet: { bg: "rgba(160,70,255,0.35)", accent: "rgba(120,30,210,0.50)" },
};
const MARK_COLORS_DARK: Record<string, { bg: string; accent: string }> = {
  red: { bg: "rgba(255,80,80,0.80)", accent: "rgba(255,130,130,0.75)" },
  orange: { bg: "rgba(255,160,40,0.65)", accent: "rgba(255,190,80,0.75)" },
  yellow: { bg: "rgba(255,220,40,0.55)", accent: "rgba(255,230,80,0.75)" },
  green: { bg: "rgba(60,190,60,0.70)", accent: "rgba(110,230,110,0.75)" },
  blue: { bg: "rgba(60,160,255,0.75)", accent: "rgba(120,180,255,0.75)" },
  violet: { bg: "rgba(200,100,255,0.80)", accent: "rgba(210,140,255,0.75)" },
};

/**
 * lliwio's stylesheet with its dark rules switched by Xaga's theme.
 *
 * `themeMode` is already resolved: Auto has followed the system, and an
 * explicit Light or Dark must not. lliwio's own `prefers-color-scheme` queries
 * would consult the system again, so each becomes a condition that always or
 * never matches.
 */
function resolveReaderCss(themeMode: ThemeMode): string {
  return readerCss.replace(
    /\(\s*prefers-color-scheme\s*:\s*dark\s*\)/g,
    themeMode === "dark" ? "(min-width: 0)" : "(max-width: -1px)"
  );
}

// ── postMessage type constants ────────────────────────────────────────────────

/** Existing: iframe notifies parent that a link was clicked. */
export const OPEN_LINK_URL = "open-url";

/** Iframe notifies parent that the user has selected text. */
export const SELECTION_MADE = "selection-made";

/** Iframe notifies parent that the selection was cleared. */
export const SELECTION_CLEARED = "selection-cleared";

/** Iframe notifies parent that the user clicked an existing highlight mark. */
export const HIGHLIGHT_CLICKED = "highlight-clicked";

/** Iframe notifies parent that Cmd-F was pressed inside the iframe. */
export const FIND_OPEN = "find-open";

/** Iframe notifies parent of the current find result count and position. */
export const FIND_RESULT = "find-result";

/** Parent → iframe: execute a text search. */
export const FIND_IN_PAGE = "find-in-page";

/** Parent → iframe: move to next (+1) or previous (−1) match. */
export const FIND_NAVIGATE = "find-navigate";

/** Parent → iframe: clear all find highlights. */
export const FIND_CLEAR = "find-clear";

/** Iframe → parent: dismiss the topmost reader surface. */
export const READER_ESCAPE = "reader-escape";

/** Parent → iframe: scroll the first mark with the given annotationId into view. */
export const SCROLL_TO_ANNOTATION = "scroll-to-annotation";

/** Parent → iframe: use the user's system accent, or the default when null. */
export const SET_ACCENT = "set-accent";

/** Parent → iframe: add author names that arrived after the document was built. */
export const SET_AUTHORS = "set-authors";

// ── Types ─────────────────────────────────────────────────────────────────────

export interface HtmlReaderStyle {
  themeMode: ThemeMode;
  palette: PaletteLayers;
  fontFamily: FontFamily;
  fontSize: number;
  lineHeight: number;
}

/** Minimal annotation shape passed into the iframe HTML template. */
export interface SerializedAnnotation {
  id: string;
  text: string[];
  occurrence: number[];
  color: string;
  note: string | null;
}

// ── Builder ───────────────────────────────────────────────────────────────────

function escapeText(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
}

/** What the publisher stated about an article, shown beneath its title. */
export interface ReaderByline {
  authors: string[];
  publishedAt?: string | null;
}

/** The byline's credit, such as "By A and B", or an empty string. Plain text. */
export function authorCredit(authors: string[]): string {
  const names = authors.map((name) => name.trim()).filter(Boolean);
  if (!names.length) return "";
  const list = new Intl.ListFormat(undefined, { type: "conjunction" });
  return `By ${list.format(names)}`;
}

/**
 * The byline paragraph, or an empty string when there are neither authors nor a
 * valid publication date. Author names are publisher text: they are escaped, never
 * markup. The date is the publisher's publication time only.
 */
function bylineHtml(byline: ReaderByline | null): string {
  if (!byline) return "";
  const credit = authorCredit(byline.authors);
  const published = byline.publishedAt ? new Date(byline.publishedAt) : null;
  // The Unix epoch is unset, as in `getEntityDate`.
  const date = published && published.getTime() ? published : null;
  const parts: string[] = [];
  if (credit) parts.push(escapeText(credit));
  if (date) {
    parts.push(
      `<time datetime="${date.toISOString()}">${escapeText(
        date.toLocaleDateString(undefined, { dateStyle: "medium" })
      )}</time>`
    );
  }
  return parts.length
    ? `<p class="xaga-reader-byline"${credit ? " data-xaga-authors" : ""}>${parts.join(" · ")}</p>`
    : "";
}

/** When the heading stays at the top and shrinks as the article scrolls. In a
 *  short frame it would cover too much of the article, so it scrolls away, as it
 *  does with reduced motion. */
const STICKY_HEADING =
  "(prefers-reduced-motion: no-preference) and (height > 20rem)";

export function buildEntryHtml(
  bodyHtml: string,
  title: string,
  style: HtmlReaderStyle,
  annotations: SerializedAnnotation[] = [],
  showReadingTime = false,
  byline: ReaderByline | null = null
): string {
  const { themeMode, palette, fontFamily, fontSize, lineHeight } = style;
  const prefersDark = themeMode === "dark";
  const fg = "var(--lliw-semanticColor__color--primary)";
  const fontStack = FONT_FAMILY_CSS[fontFamily];
  const fontFamilyOverride = fontStack
    ? `--lliw-typography__font-family: ${fontStack};`
    : "";

  // Embed annotations in a non-executed <script type="application/json"> data
  // island (see the return below). See
  // docs/architecture/security/handling_persisted_content.md, "Rendering," for
  // why this must stay out of the executable <script> and why "<" is escaped.
  //
  // If you change anything inside the executable <script> below, the bundled CSP
  // hash MUST be regenerated: run `node scripts/csp-hash.mjs` and paste the
  // printed value into app.security.csp (script-src) in src-tauri/tauri.conf.json.
  const annotationsJson = JSON.stringify(annotations).replace(/</g, "\\u003c");
  return `<!DOCTYPE html>
<html data-theme="${themeMode}" data-palette="${paletteAttribute(palette)}">
  <head>
    <meta charset="utf-8">
    <style>
      ${resolveReaderCss(themeMode)}
      ${layoutCss}
      ${paletteCss}
      :root {
        color-scheme: ${themeMode};
        ${fontFamilyOverride}
        --lliw-typography__font-size: ${fontSize}px;
        --lliw-typography__rhythm-unit: ${fontSize * lineHeight}px;

        /* lliwio's dark primary background is black, which is darker than the
           panes around the article. Increased contrast keeps lliwio's own. */
        @media not (prefers-contrast: more) {
          --lliw-semanticColor__background-color--primary: var(--system-text-background);
        }
      }
      @keyframes header__h1--scale {
        from {
          background-color: transparent;
        }
        to {
          background-color: var(--lliw-semanticColor__background-color--primary);
          font-size: round(down, var(--lliw-1) * 1rem, 1px);
          font-weight: 700;
          font-width: 50%;
          line-height: round(up, 1em, 1rlh);
        }
      }
      @keyframes header__h1-after--width {
        from {
          width: 0%;
        }
        to {
          width: 100%;
        }
      }
      body{
        margin:0 0 4.5rem 0;
        padding: var(--article-padding-block-start) var(--article-padding-inline) 0;
      }
      /* The header holds the heading, byline, and reading time. It makes no box
         of its own, so the sticky heading inside it is positioned against the
         whole document and keeps its place for the full length of the article. */
      body>header {
        display: contents;
      }
      /* The heading shares the article's edges. The spacer takes the heading's
         width, so the title wraps to the same lines in both and the spacer
         reserves the heading's full height. */
      body>header>.xaga-reader-heading,
      body>header>h1[aria-hidden] {
        max-width: var(--article-width-max);
        margin: 0 auto;
      }
      body>header>.xaga-reader-heading {
        @media ${STICKY_HEADING} {
          position: sticky;
          top: 0;
        }
      }
      .xaga-reader-title {
        display: block;
        line-height: max(round(up, 1em / 1rlh, 1px), 1em);
        max-height: round(up, 20vh, 1lh);
        overflow-y: hidden;

        /* The heading scrolls away here, so it can take more than the screen. */
        @media (height <= 20rem) {
          max-height: round(up, 20rem, 1lh);
        }
      }
      /* The progress rule takes height below the heading; the spacer reserves it. */
      @media ${STICKY_HEADING} {
        body>header>.xaga-reader-heading>h1::after,
        body>header>h1[aria-hidden]::after {
          border-top: 2px solid transparent;
          content: '';
          display: block;
          height: 3px;
        }
      }
      body>header>.xaga-reader-heading>h1 {
        /*background-color: var(--lliw-semanticColor__background-color--primary);*/
        display: block;
        width: 100%;

        /* WebKit does not support this as of Oct 2026 */
        @media (prefers-reduced-transparency: no-preference) {
          background-color: oklch(from var(--lliw-semanticColor__background-color--primary) l c h / 0.8125);
        }

        @media ${STICKY_HEADING} {
          animation-name: header__h1--scale;
          animation-timeline: scroll(nearest);
          animation-fill-mode: both;
          animation-range: 0 min(20cqh, 100%);
          position: absolute;
          top: 0;

          &::after {
            animation-name: header__h1-after--width;
            animation-timeline: scroll(nearest);
            animation-fill-mode: both;
            border-top-color: var(--accent);
          }
        }
      }
      /* header spacer is hidden from AT */
      body>header>h1[aria-hidden] {
        display: none;

        @media ${STICKY_HEADING} {
          display: block;
          pointer-events: none;
          top: 0;
          visibility: hidden;
          width: 100%;
          z-index: -1;
        }
      }
      article, body > header > .xaga-reading-time, body > header > .xaga-reader-byline {
        max-width: var(--article-width-max);
        margin: 1rlh auto;
      }
      /* The byline and reading time belong to the heading, so they sit directly
         under it and against each other. Margins stay whole lines (rlh), which
         keeps the article body on the reader's vertical rhythm. */
      body > header > .xaga-reader-byline,
      body > header > .xaga-reading-time {
        margin-top: 0;
      }
      body > header > .xaga-reader-byline:has(+ .xaga-reading-time) {
        margin-bottom: 0;
      }
      img {
        max-width: 100%;
        height: auto;

        @supports (height: calc-size(auto, size)) {
          --rhythm: var(--lliw-typography__rhythm-unit);
          inline-size: auto;
          max-inline-size: 100%;
          block-size: calc-size(
            auto,
            min(size, max(var(--rhythm), round(down, size, var(--rhythm))))
          );
        }
      }
      .xaga-unavailable-image {
        display: block;
        padding: 0.5em 0;
        white-space: pre-wrap;
      }
      .xaga-image-title {
        display: block;
        font-size: 0.9em;
        margin-top: 0.25em;
      }
      audio, video {
        display: none;
      }
      a {
        cursor: pointer;
      }
      table {
        border-collapse: collapse;
        width: 100%;
      }
      th, td {
        border: 1px solid var(--lliw-semanticColor__color--tertiary);
        padding: 0.4rem 0.6rem;
      }
      ${Object.entries(prefersDark ? MARK_COLORS_DARK : MARK_COLORS_LIGHT)
        .map(
          ([name, t]) =>
            `mark[data-ann-color="${name}"]{background:${t.bg};border-radius:2px;cursor:pointer;outline:1px solid ${t.accent}${prefersDark ? ";color:#000000" : ""}}` +
            `mark[data-ann-color="${name}"]:hover{background:${t.accent};color:${prefersDark ? "#000000" : fg}}`
        )
        .join("")}
      mark.xf {
        background: ${prefersDark ? "#7b6200" : "#fff176"};
        border-radius: 2px;
        color: inherit;
      }
      mark.xf.xfa {
        background: ${prefersDark ? "#e65100" : "#ff9800"};
        border-radius: 2px;
        color: ${prefersDark ? "#fff" : "#000"};
        outline: 2px solid ${prefersDark ? "#ff6d00" : "#e65100"};
      }
    </style>
  </head>
  <body>
    <header>
      <div class="xaga-reader-heading">
        <h1><span class="xaga-reader-title">${escapeText(title)}</span></h1>
      </div>
      <!-- h1 spacer to keep the scroll position stable -->
      <h1 aria-hidden="true"><span class="xaga-reader-title">${escapeText(title)}</span></h1>
      ${bylineHtml(byline)}
    </header>
    <article${showReadingTime ? ' data-xaga-reading-time=""' : ""}>${bodyHtml}</article>
    <script type="application/json" id="__xaga_annotations__">${annotationsJson}</script><script>
    document.addEventListener('error', function(event) {
      const img = event.target;
      if (!(img instanceof HTMLImageElement)) return;
      const alternative = img.getAttribute('alt')?.trim();
      const title = img.getAttribute('title')?.trim();
      const fallback = document.createElement('span');
      fallback.className = 'xaga-unavailable-image';
      fallback.textContent = alternative || title || 'Image unavailable';
      if (alternative && title && title !== alternative) {
        const detail = document.createElement('span');
        detail.className = 'xaga-image-title';
        detail.textContent = title;
        fallback.append(detail);
      }
      img.replaceWith(fallback);
    }, true);
    var __ANNOTATIONS__ = JSON.parse(document.getElementById('__xaga_annotations__').textContent || '[]');
    var __ARTICLE__ = document.querySelector('article');
    let readingTime;

    if (__ARTICLE__.hasAttribute('data-xaga-reading-time') &&
        getComputedStyle(__ARTICLE__).display !== 'none') {
      const words = new Intl.Segmenter(undefined, { granularity: 'word' });
      let count = 0;
      for (const segment of words.segment(__ARTICLE__.innerText)) {
        if (segment.isWordLike) count++;
      }
      if (count) {
        const minutes = Math.ceil(count / 200);
        readingTime = document.createElement('p');
        readingTime.className = 'xaga-reading-time';
        const time = document.createElement('time');
        time.dateTime = 'PT' + minutes + 'M';
        time.textContent = 'Reading time: ' + minutes + (minutes === 1 ? ' minute' : ' minutes');
        readingTime.append(time);
        document.querySelector('body > header').append(readingTime);
      }
    }

    // ── Helpers ────────────────────────────────────────────────────────────────

    // Build a TreeWalker that visits only perceivable text nodes outside
    // <script>, <style>, and existing <mark data-ann-id> elements (to avoid
    // double-counting).
    function makeTextWalker(root) {
      return document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
        acceptNode: function(node) {
          var p = node.parentElement;
          while (p && p !== root) {
            var tag = p.tagName ? p.tagName.toUpperCase() : '';
            if (p === readingTime || tag === 'SCRIPT' || tag === 'STYLE') return NodeFilter.FILTER_REJECT;
            if (p.getAttribute && p.getAttribute('aria-hidden') === 'true') return NodeFilter.FILTER_REJECT;
            if (tag === 'MARK' && p.dataset && p.dataset.annId) return NodeFilter.FILTER_REJECT;
            p = p.parentElement;
          }
          return NodeFilter.FILTER_ACCEPT;
        }
      });
    }

    // Block-level tags that delimit segment boundaries.
    var BLOCK_TAGS = {P:1,H1:1,H2:1,H3:1,H4:1,H5:1,H6:1,LI:1,BLOCKQUOTE:1,TD:1,TH:1,PRE:1,DIV:1,SECTION:1,ARTICLE:1};
    function closestBlock(node, root) {
      var el = node.parentElement;
      while (el && el !== root) {
        if (BLOCK_TAGS[el.tagName ? el.tagName.toUpperCase() : '']) return el;
        el = el.parentElement;
      }
      return root;
    }

    // Apply one segment of an annotation highlight to the document.
    // segText is the exact string to find; targetOcc is the 0-based occurrence index.
    function applyHighlightSegment(id, segText, targetOcc, color, note) {
      var walker = makeTextWalker(__ARTICLE__);
      var count = 0;
      var node;

      while ((node = walker.nextNode())) {
        var text = node.nodeValue;
        var start = 0;
        var idx;
        while ((idx = text.indexOf(segText, start)) !== -1) {
          if (count === targetOcc) {
            try {
              var range = document.createRange();
              range.setStart(node, idx);
              range.setEnd(node, idx + segText.length);
              var mark = document.createElement('mark');
              mark.dataset.annId = id;
              mark.dataset.annText = segText;
              mark.dataset.annColor = color;
              if (note) mark.title = note;
              range.surroundContents(mark);

              (function(m) {
                m.addEventListener('click', function(e) {
                  if (e.target && e.target.closest && e.target.closest('a[href]')) return;
                  e.stopPropagation();
                  var rect = m.getBoundingClientRect();
                  window.parent.postMessage({
                    type: '${HIGHLIGHT_CLICKED}',
                    annotationId: m.dataset.annId,
                    text: m.dataset.annText,
                    rect: { top: rect.top, left: rect.left, width: rect.width, height: rect.height }
                  }, '*');
                });
              })(mark);
            } catch (e) {
              console.warn('[xaga] Could not apply highlight segment:', segText, e);
            }
            return;
          }
          count++;
          start = idx + segText.length;
        }
      }
    }

    // Apply all segments of an annotation (ann.text[] / ann.occurrence[]).
    function applyHighlight(ann) {
      for (var i = 0; i < ann.text.length; i++) {
        applyHighlightSegment(ann.id, ann.text[i], ann.occurrence[i], ann.color, ann.note);
      }
    }

    // Remove all highlight marks with the given annotationId, unwrapping text content.
    function removeHighlight(annotationId) {
      var marks = __ARTICLE__.querySelectorAll('mark[data-ann-id="' + annotationId + '"]');
      for (var i = 0; i < marks.length; i++) {
        var mark = marks[i];
        var parent = mark.parentNode;
        while (mark.firstChild) parent.insertBefore(mark.firstChild, mark);
        parent.removeChild(mark);
      }
      __ARTICLE__.normalize();
    }

    // Collect text segments and their occurrence indices from the current selection.
    // Splits at block-level boundaries so each segment can be highlighted independently.
    // Returns { texts: string[], occurrences: number[] } or null when no selection.
    function getSegmentsAndOccurrences() {
      var sel = window.getSelection();
      if (!sel || sel.isCollapsed) return null;
      var range = sel.getRangeAt(0);
      if (!__ARTICLE__.contains(range.startContainer) || !__ARTICLE__.contains(range.endContainer)) return null;

      // Collect all text nodes in document order (for occurrence counting).
      var allNodes = [];
      var walkerAll = makeTextWalker(__ARTICLE__);
      var n;
      while ((n = walkerAll.nextNode())) allNodes.push(n);

      // Find text nodes that overlap with the selection range and record
      // the selected portion of each one.
      var selected = []; // { node, text, startOff }
      for (var i = 0; i < allNodes.length; i++) {
        var node = allNodes[i];
        var nodeRange = document.createRange();
        nodeRange.selectNodeContents(node);

        // Node ends before selection starts — skip.
        if (range.compareBoundaryPoints(Range.END_TO_START, nodeRange) >= 0) continue;
        // Node starts after selection ends — stop.
        if (range.compareBoundaryPoints(Range.START_TO_END, nodeRange) <= 0) break;

        var startOff = (node === range.startContainer) ? range.startOffset : 0;
        var endOff   = (node === range.endContainer)   ? range.endOffset   : node.nodeValue.length;
        var text = node.nodeValue.slice(startOff, endOff);
        if (text) selected.push({ node: node, text: text, startOff: startOff });
      }

      if (selected.length === 0) return null;

      // Each text node's contribution is its own segment. This ensures that selections
      // crossing inline elements (e.g. <a>, <strong>) remain findable — concatenating
      // across text nodes produces a string that exists in no single text node, breaking
      // indexOf-based highlight application. Whitespace-only nodes (e.g. newlines between
      // block elements) are filtered out.
      var segments = selected
        .filter(function(s) { return s.text.trim() !== ''; })
        .map(function(s) { return { text: s.text, startNode: s.node, startOff: s.startOff }; });

      if (segments.length === 0) return null;

      // For each segment, count how many times its text appeared in the document
      // before the occurrence that is part of our selection.
      // If the segment text spans multiple DOM nodes (inline elements), it won't be
      // found in any single text node — fall back to occurrence 0, which is correct
      // for virtually all real-world cross-inline-element selections.
      var texts = [];
      var occurrences = [];

      for (var si = 0; si < segments.length; si++) {
        var seg = segments[si];
        texts.push(seg.text);

        var count = 0;
        var found = false;
        for (var i = 0; i < allNodes.length && !found; i++) {
          var node = allNodes[i];
          var nodeText = node.nodeValue;
          var start = 0;
          var idx;
          while ((idx = nodeText.indexOf(seg.text, start)) !== -1) {
            if (node === seg.startNode && idx === seg.startOff) {
              found = true;
              break;
            }
            count++;
            start = idx + seg.text.length;
          }
        }
        occurrences.push(count); // 0 when not found (cross-node segment)
      }

      return { texts: texts, occurrences: occurrences };
    }

    // ── Init: apply stored highlights ──────────────────────────────────────────

    document.addEventListener('DOMContentLoaded', function() {
      __ANNOTATIONS__.forEach(applyHighlight);
    });

    // ── Selection detection ────────────────────────────────────────────────────

    document.addEventListener('mouseup', function(e) {
      // If the click landed on a highlight mark, let the mark's own click handler
      // post HIGHLIGHT_CLICKED. Suppressing SELECTION_CLEARED here prevents the
      // tooltip from being opened and immediately dismissed.
      if (e.target && e.target.closest && e.target.closest('mark[data-ann-id]')) return;
      setTimeout(function() {
        var sel = window.getSelection();
        if (!sel || sel.isCollapsed || !sel.toString().trim()) {
          window.parent.postMessage({ type: '${SELECTION_CLEARED}' }, '*');
          return;
        }
        var result = getSegmentsAndOccurrences();
        if (!result) {
          window.parent.postMessage({ type: '${SELECTION_CLEARED}' }, '*');
          return;
        }
        var range = sel.getRangeAt(0);
        var rect = range.getBoundingClientRect();
        window.parent.postMessage({
          type: '${SELECTION_MADE}',
          texts: result.texts,
          occurrences: result.occurrences,
          rect: { top: rect.top, left: rect.left, width: rect.width, height: rect.height }
        }, '*');
      }, 10);
    });

    // ── Find-in-page ───────────────────────────────────────────────────────────

    var __findMatches__ = [];
    var __findCurrent__ = -1;

    function clearFindMarks() {
      var marks = document.querySelectorAll('mark.xf');
      for (var i = 0; i < marks.length; i++) {
        var m = marks[i];
        var p = m.parentNode;
        while (m.firstChild) p.insertBefore(m.firstChild, m);
        p.removeChild(m);
      }
      document.body.normalize();
      __findMatches__ = [];
      __findCurrent__ = -1;
    }

    function findInPage(query) {
      clearFindMarks();
      if (!query) {
        window.parent.postMessage({ type: '${FIND_RESULT}', total: 0, current: 0 }, '*');
        return;
      }
      var lower = query.toLowerCase();
      var walker = makeTextWalker(document.body);
      var node;
      var collected = [];
      while ((node = walker.nextNode())) {
        var text = node.nodeValue.toLowerCase();
        var start = 0;
        var idx;
        while ((idx = text.indexOf(lower, start)) !== -1) {
          collected.push({ node: node, start: idx, end: idx + query.length });
          start = idx + lower.length;
        }
      }
      // Apply marks in reverse so earlier ranges stay valid after DOM mutations.
      var markEls = [];
      for (var i = collected.length - 1; i >= 0; i--) {
        try {
          var range = document.createRange();
          range.setStart(collected[i].node, collected[i].start);
          range.setEnd(collected[i].node, collected[i].end);
          var mark = document.createElement('mark');
          mark.className = 'xf';
          range.surroundContents(mark);
          markEls.unshift(mark);
        } catch (e) {}
      }
      __findMatches__ = markEls;
      if (__findMatches__.length > 0) {
        __findCurrent__ = 0;
        __findMatches__[0].className = 'xf xfa';
        __findMatches__[0].scrollIntoView({ block: 'center', behavior: 'smooth' });
      }
      window.parent.postMessage({
        type: '${FIND_RESULT}',
        total: __findMatches__.length,
        current: __findMatches__.length > 0 ? 1 : 0
      }, '*');
    }

    function navigateFind(direction) {
      if (__findMatches__.length === 0) return;
      __findMatches__[__findCurrent__].className = 'xf';
      __findCurrent__ = (__findCurrent__ + direction + __findMatches__.length) % __findMatches__.length;
      __findMatches__[__findCurrent__].className = 'xf xfa';
      __findMatches__[__findCurrent__].scrollIntoView({ block: 'center', behavior: 'smooth' });
      window.parent.postMessage({
        type: '${FIND_RESULT}',
        total: __findMatches__.length,
        current: __findCurrent__ + 1
      }, '*');
    }

    document.addEventListener('keydown', function(e) {
      if ((e.metaKey || e.ctrlKey) && e.key === 'f') {
        e.preventDefault();
        window.parent.postMessage({ type: '${FIND_OPEN}' }, '*');
      } else if (e.key === 'Escape') {
        window.parent.postMessage({ type: '${READER_ESCAPE}' }, '*');
      }
    });

    // ── Link interception (existing) ───────────────────────────────────────────

    document.addEventListener('click', function(e) {
      var a = e.target.closest('a[href]');
      if (a) {
        e.preventDefault();
        window.parent.postMessage({ type: '${OPEN_LINK_URL}', url: a.href }, '*');
      }
    });

    // ── Late author names ──────────────────────────────────────────────────────

    // Adds the credit as text, once, and keeps the reader's place in the article.
    function setAuthors(credit) {
      var header = document.querySelector('body > header');
      var byline = header.querySelector('.xaga-reader-byline');
      if (!credit || (byline && byline.hasAttribute('data-xaga-authors'))) return;
      var scrolled = window.scrollY;
      var top = __ARTICLE__.getBoundingClientRect().top;
      if (byline) {
        byline.prepend(credit + ' · ');
      } else {
        byline = document.createElement('p');
        byline.className = 'xaga-reader-byline';
        byline.textContent = credit;
        header.insertBefore(byline, readingTime || null);
      }
      byline.setAttribute('data-xaga-authors', '');
      if (!scrolled) return;
      var moved = __ARTICLE__.getBoundingClientRect().top - top;
      if (moved) window.scrollTo({ top: scrolled + moved, behavior: 'instant' });
    }

    // ── Parent → iframe messages ───────────────────────────────────────────────

    window.addEventListener('message', function(e) {
      var msg = e.data;
      if (!msg || !msg.type) return;
      if (msg.type === 'apply-highlights') {
        msg.annotations.forEach(applyHighlight);
        var sel = window.getSelection();
        if (sel) sel.removeAllRanges();
      } else if (msg.type === 'remove-highlight') {
        removeHighlight(msg.annotationId);
      } else if (msg.type === '${FIND_IN_PAGE}') {
        findInPage(msg.query || '');
      } else if (msg.type === '${FIND_NAVIGATE}') {
        navigateFind(msg.direction);
      } else if (msg.type === '${FIND_CLEAR}') {
        clearFindMarks();
        window.parent.postMessage({ type: '${FIND_RESULT}', total: 0, current: 0 }, '*');
      } else if (msg.type === '${SCROLL_TO_ANNOTATION}') {
        var mark = __ARTICLE__.querySelector('mark[data-ann-id="' + msg.annotationId + '"]');
        if (mark) mark.scrollIntoView({ block: 'center', behavior: 'smooth' });
      } else if (msg.type === '${SET_ACCENT}') {
        if (msg.accent) document.documentElement.style.setProperty('--accent', msg.accent);
        else document.documentElement.style.removeProperty('--accent');
      } else if (msg.type === '${SET_AUTHORS}') {
        setAuthors(msg.credit);
      }
    });
  </script>
  </body>
</html>`;
}
