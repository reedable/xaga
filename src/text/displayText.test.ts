import { describe, expect, it } from "vitest";
import {
  displayAddress,
  displayTitle,
  feedText,
  visibleText,
} from "./displayText";

describe("feedText", () => {
  it.each([
    ["plain text", "News & Views", "News & Views"],
    ["escaped markup", "Drawing with &lt;canvas&gt;", "Drawing with <canvas>"],
    ["raw markup", "Drawing with <canvas>", "Drawing with"],
    ["formatting", "<p>Learn <b>shapes</b></p>", "Learn shapes"],
    [
      "a script beside escaped markup",
      "Drawing with &lt;canvas&gt;<script>steal()</script>",
      "Drawing with <canvas>",
    ],
    ["an event handler", "Hi<img src=x onerror=steal()>", "Hi"],
    [
      "an escaped attack, which stays words",
      "Drawing &lt;img src=x onerror=steal()&gt;",
      "Drawing <img src=x onerror=steal()>",
    ],
    ["markup that was escaped twice", "&amp;lt;b&amp;gt;", "&lt;b&gt;"],
    ["an escaped hidden character", "a&#x202E;b&#8203;c", "abc"],
    ["a comparison", "1 < 2 & 3 > 2", "1 < 2 & 3 > 2"],
    ["an unfinished tag", "Hello <img src=x onerror=steal()", "Hello"],
  ])("shows %s", (_, saved, shown) => {
    expect(feedText(saved)).toBe(shown);
    // The second reading comes from memory.
    expect(feedText(saved)).toBe(shown);
  });
});

describe("visibleText", () => {
  it.each([
    ["control characters", "a\u0000b\u0007c\u001Bd\u007Fe\u0085f", "abcdef"],
    ["direction overrides", "invoice\u202Egpj.exe\u202C", "invoicegpj.exe"],
    ["an override in Hebrew", "שלום\u202Eabc\u202C", "שלוםabc"],
    ["direction marks in Latin", "a\u200Eb\u200Fc\u061Cd", "abcd"],
    ["isolates in Latin", "a\u2067b\u2069c", "abc"],
    ["hidden spaces", "a\u200Bb\u2060c\uFEFFd\u00ADe\u3164f", "abcdef"],
    ["joiners in Latin", "pay\u200Dpal\u200C", "paypal"],
    ["hidden tag characters", "hi\u{E0041}\u{E0042}\u{E007F}", "hi"],
    ["a run of variation selectors", "a\uFE0F\uFE01\u{E0100}b", "a\uFE0Fb"],
    ["annotation characters", "a\uFFF9b\uFFFAc\uFFFB", "abc"],
    ["an isolate left open", "שלום \u2067abc", "שלום abc"],
    ["an embedding left open", "שלום \u202Babc\nd\u202C", "שלום abc\nd"],
    ["an unmatched end", "שלום\u2069\u202C", "שלום"],
    [
      "an embedding left open in an isolate",
      "ש\u2067\u202Ba\u2069",
      "ש\u2067a\u2069",
    ],
  ])("removes %s", (_, text, shown) => {
    expect(visibleText(text)).toBe(shown);
  });

  it.each([
    ["lines and tabs", "a\tb\nc\r\nd"],
    ["Hebrew with a direction mark", "שלום C++\u200F!"],
    ["Hebrew with an isolate", "קראו \u2066C++ (2024)\u2069 עכשיו"],
    ["Arabic with an embedding", "مرحبا \u202Aabc!\u202C"],
    ["Persian with a non-joiner", "می\u200Cخواهم"],
    ["Hindi with joiners", "क्\u200Dष क्\u200Cष"],
    ["Mongolian with a selector", "ᠠ\u180B"],
    ["a family", "👩\u200D👩\u200D👧\u200D👦"],
    ["a skin tone in a sequence", "👩🏽\u200D🚀"],
    ["emoji with selectors", "❤\uFE0F\u200D🔥 1\uFE0F\u20E3 🏳\uFE0F\u200D🌈"],
    [
      "Scotland's flag",
      "🏴\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}",
    ],
    ["accents and other scripts", "Café 日本語 한국어 Привет"],
  ])("keeps %s", (_, text) => {
    expect(visibleText(text)).toBe(text);
  });
});

it("treats only titles from a publisher as HTML", () => {
  const title = "<b>a</b>\u200Bb";
  expect(displayTitle({ __kind: "feed", title })).toBe("ab");
  expect(displayTitle({ __kind: "entry", title })).toBe("ab");
  expect(displayTitle({ __kind: "annotation", title })).toBe("<b>a</b>b");
  expect(displayTitle({ __kind: "topic", title })).toBe(title);
  expect(displayTitle({ title })).toBe(title);
});

it("shows hidden characters in an address without changing where it leads", () => {
  const url = "https://example.com/a\u202Eb\u200Bc?q=é";
  expect(displayAddress(url)).toBe(
    "https://example.com/a%E2%80%AEb%E2%80%8Bc?q=é"
  );
  expect(new URL(displayAddress(url)).href).toBe(new URL(url).href);
});
