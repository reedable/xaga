import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { RefreshButton } from "./RefreshButton";

let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
beforeEach(() => {
  container = document.body.appendChild(document.createElement("div"));
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

const setMotion = (allowed: boolean) =>
  vi.stubGlobal("matchMedia", () => ({
    matches: allowed,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
const render = (refreshing: boolean) =>
  act(async () =>
    root.render(
      <RefreshButton
        title="Refresh"
        aria-label="Refresh"
        refreshing={refreshing}
        refreshingColor="red"
      />
    )
  );
const look = () => container.querySelector("svg")!.getAttribute("class");
const completeTurn = () =>
  act(async () => {
    // React listens for the prefixed name where jsdom has no AnimationEvent.
    for (const name of ["animationiteration", "webkitAnimationIteration"])
      container
        .querySelector("svg")!
        .dispatchEvent(new Event(name, { bubbles: true }));
  });

it("completes the icon's turn after the refresh ends", async () => {
  setMotion(true);
  await render(false);
  const still = look();
  await render(true);
  const turning = look();
  expect(turning).not.toBe(still);
  await completeTurn();
  expect(look()).toBe(turning);

  await render(false);
  expect(look()).toBe(turning);
  await completeTurn();
  expect(look()).toBe(still);
});

it("returns to its normal look at once when motion is reduced", async () => {
  setMotion(false);
  await render(false);
  const still = look();
  await render(true);
  expect(look()).not.toBe(still);
  await render(false);
  expect(look()).toBe(still);
});
