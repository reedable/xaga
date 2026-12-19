import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import HighlightedName from "./HighlightedName";
import { NameHighlightContext } from "./NameHighlightContext";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

it.each([
  ["Banana Bank", "an", ["an", "an", "an"]],
  ["Anthropic", "an", ["An"]],
  ["Business", "an", []],
  ["Business", "", []],
  // "İ" lowers to two code units, which must not shift later matches.
  ["İstanbul News", "news", ["News"]],
  ["A (b) [c]", "(b) [", ["(b) ["]],
])("keeps %j whole and marks each match of %j", async (name, filter, marks) => {
  const container = document.createElement("div");
  const root = createRoot(container);
  await act(async () =>
    root.render(
      <NameHighlightContext.Provider value={filter}>
        <HighlightedName name={name} />
      </NameHighlightContext.Provider>
    )
  );
  expect(container.textContent).toBe(name);
  expect(
    [...container.querySelectorAll("mark")].map((mark) => mark.textContent)
  ).toEqual(marks);
  await act(async () => root.unmount());
});
