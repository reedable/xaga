import DOMPurify from "dompurify";

// Security-critical: Feed data is untrusted, and so is what is read back from a
// saved file. These functions turn it into the text that Xaga displays. The result
// is plain text. Never parse it as HTML, and never pass it through again.
//
// Read docs/architecture/security/handling_persisted_content.md before
// making any changes.

/** Control characters, and characters that have no appearance of their own. */
const HIDDEN =
  /(?![\t\n\r])[\p{Cc}\p{Default_Ignorable_Code_Point}\u2028\u2029\uFFF9-\uFFFB]/u;
const EVERY_HIDDEN = new RegExp(HIDDEN, "gu");

const RIGHT_TO_LEFT =
  /(?=\p{L})[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFC\u{10800}-\u{10FFF}\u{1E800}-\u{1EFFF}]/u;
const DIRECTION_MARK = /[\u061C\u200E\u200F]/;
const VARIATION_SELECTOR =
  /[\u180B-\u180D\u180F\uFE00-\uFE0F\u{E0100}-\u{E01EF}]/u;

// Letters of these scripts never join, so a joiner among them is only hidden.
const UNJOINED =
  /[\p{Script=Latin}\p{Script=Greek}\p{Script=Cyrillic}\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u;
const LETTER_OR_MARK = /[\p{L}\p{M}]/u;
const EMOJI_END = /[\p{Extended_Pictographic}\p{Emoji_Modifier}\uFE0F]/u;
const EMOJI = /\p{Extended_Pictographic}/u;
/** A flag such as Scotland's, which spells its region in tag characters. */
const FLAG =
  /^\u{1F3F4}[\u{E0030}-\u{E0039}\u{E0061}-\u{E007A}]{3,6}\u{E007F}/u;

const EMBEDDING = /[\u202A\u202B]/;
const OVERRIDE = /[\u202D\u202E]/;
const ISOLATE = /[\u2066-\u2068]/;
const END_EMBEDDING = "\u202C";
const END_ISOLATE = "\u2069";

export function hasRightToLeft(text: string): boolean {
  return RIGHT_TO_LEFT.test(text);
}

/** Whether a joiner, selector, or filler shapes the characters beside it. */
function shapesText(character: string, before: string, after: string) {
  if (VARIATION_SELECTOR.test(character))
    return !!before && !/\s/.test(before) && !VARIATION_SELECTOR.test(before);
  switch (character) {
    case "\u200C":
    case "\u200D":
      return (
        (LETTER_OR_MARK.test(before) && !UNJOINED.test(before)) ||
        (character === "\u200D" && EMOJI_END.test(before) && EMOJI.test(after))
      );
    case "\u034F":
      return /\p{M}/u.test(before) && !HIDDEN.test(before);
    case "\u115F":
      return /[\u1161-\u11A7]/.test(after);
    case "\u1160":
      return /[\u1100-\u115E]/.test(before);
    default:
      return false;
  }
}

/**
 * Removes control characters, and characters that hide text or change its
 * direction. Keeps those that right-to-left text, joined scripts, and emoji need.
 * `rightToLeft` says whether the text around this one is right to left.
 */
export function visibleText(
  text: string,
  rightToLeft = hasRightToLeft(text)
): string {
  if (!HIDDEN.test(text)) return text;
  const characters = [...text];
  const kept: string[] = [];
  // Where each open embedding, isolate, or removed override is in `kept`.
  let open: { kind: "embedding" | "isolate" | "override"; at: number }[] = [];
  const close = (from: number) => {
    for (const { at } of open.splice(from)) if (at >= 0) kept[at] = "";
  };
  let before = "";
  for (let i = 0; i < characters.length; i += 1) {
    const character = characters[i];
    const flag =
      character === "\u{1F3F4}" &&
      FLAG.exec(characters.slice(i, i + 8).join(""))?.[0];
    if (flag) {
      kept.push(flag);
      i += [...flag].length - 1;
      before = character;
    } else if (!HIDDEN.test(character)) {
      // A direction change ends with its line.
      if (character === "\n" || character === "\r") close(0);
      kept.push(character);
      before = character;
    } else if (/[\u2028\u2029]/.test(character)) {
      close(0);
      kept.push("\n");
      before = "\n";
    } else if (shapesText(character, before, characters[i + 1] ?? "")) {
      kept.push(character);
      before = character;
    } else if (OVERRIDE.test(character)) {
      open.push({ kind: "override", at: -1 });
    } else if (!rightToLeft) {
      // Left-to-right text needs none of the characters below.
    } else if (DIRECTION_MARK.test(character)) {
      kept.push(character);
    } else if (EMBEDDING.test(character) || ISOLATE.test(character)) {
      open.push({
        kind: ISOLATE.test(character) ? "isolate" : "embedding",
        at: kept.push(character) - 1,
      });
    } else if (character === END_EMBEDDING) {
      const last = open.at(-1);
      if (last && last.kind !== "isolate") {
        open.pop();
        if (last.kind === "embedding") kept.push(character);
      }
    } else if (character === END_ISOLATE) {
      const start = open.findLastIndex(({ kind }) => kind === "isolate");
      if (start >= 0) {
        close(start + 1);
        open = open.slice(0, start);
        kept.push(character);
      }
    }
  }
  // One left open would change the direction of what Xaga displays after it.
  close(0);
  return kept.join("");
}

const converted = new Map<string, string>();
const MAX_CONVERTED = 4096;

/**
 * The text of a Feed title, article title, or Feed description. The publisher may
 * send HTML, so its tags are removed and its escaped characters are decoded once.
 */
export function feedText(html: string): string {
  if (!/[<&]/.test(html)) return visibleText(html).trim();
  let text = converted.get(html);
  if (text === undefined) {
    const fragment = DOMPurify.sanitize(html, {
      ALLOWED_TAGS: [],
      ALLOWED_ATTR: [],
      RETURN_DOM_FRAGMENT: true,
    });
    text = visibleText(fragment?.textContent ?? "").trim();
    // Lists sort and filter by these names, which asks for each many times.
    if (converted.size >= MAX_CONVERTED) converted.clear();
    converted.set(html, text);
  }
  return text;
}

/**
 * The title to display for anything Xaga lists. Feed and article titles come from
 * the publisher. Topics, Tags, and folders are named by the user, as plain text.
 */
export function displayTitle(entity: {
  title: string;
  __kind?: string;
}): string {
  switch (entity.__kind) {
    case "feed":
    case "entry":
      return feedText(entity.title);
    case "annotation":
    case "site":
      return visibleText(entity.title);
    default:
      return entity.title;
  }
}

/**
 * An address to display. Hidden characters are shown percent-encoded, as they are
 * sent, so the address on screen is the one that opens.
 */
export function displayAddress(url: string): string {
  return url.replace(EVERY_HIDDEN, encodeURIComponent);
}
