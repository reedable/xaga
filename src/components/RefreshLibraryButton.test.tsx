import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { RefreshLibraryButton } from "./RefreshLibraryButton";

it("completes the icon's turn after the refresh ends", async () => {
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const render = (refreshing: boolean) =>
    act(async () =>
      root.render(
        <RefreshLibraryButton
          data-testid="refresh"
          refreshing={refreshing}
          disabled={refreshing}
          onClick={vi.fn()}
        />
      )
    );
  const icon = () => container.querySelector("svg")!;
  const completeTurn = () =>
    act(async () => {
      // React listens for the prefixed name where jsdom has no AnimationEvent.
      for (const name of ["animationiteration", "webkitAnimationIteration"])
        icon().dispatchEvent(new Event(name, { bubbles: true }));
    });

  await render(false);
  const still = icon().getAttribute("class");
  await render(true);
  const turning = icon().getAttribute("class");
  expect(turning).not.toBe(still);
  await completeTurn();
  expect(icon().getAttribute("class")).toBe(turning);

  await render(false);
  expect(icon().getAttribute("class")).toBe(turning);
  await completeTurn();
  expect(icon().getAttribute("class")).toBe(still);

  await act(async () => root.unmount());
  container.remove();
});
