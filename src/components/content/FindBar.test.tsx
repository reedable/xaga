import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { FindBar } from "./FindBar";

it("leaves the text to find as typed", async () => {
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  await act(async () =>
    root.render(
      <FindBar
        query=""
        current={0}
        total={0}
        onChange={vi.fn()}
        onNavigate={vi.fn()}
        onClose={vi.fn()}
      />
    )
  );

  const input = container.querySelector("input")!;
  for (const name of ["autocomplete", "autocorrect", "autocapitalize"])
    expect(input.getAttribute(name)).toBe("off");
  expect(input.getAttribute("spellcheck")).toBe("false");

  await act(async () => root.unmount());
  container.remove();
});
