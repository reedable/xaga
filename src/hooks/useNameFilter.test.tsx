import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useNameFilter } from "./useNameFilter";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let root: ReturnType<typeof createRoot>;
let observed: ReturnType<typeof useNameFilter>;

function Observer({ library }: { library: string }) {
  const value = useNameFilter(library);
  useEffect(() => {
    observed = value;
  });
  return null;
}
const render = (library: string) =>
  act(async () => root.render(<Observer library={library} />));

beforeEach(() => {
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
});

it("keeps the text until the active library changes", async () => {
  await render("one");
  await act(async () => observed.setNameFilter("alpha"));
  await render("one");
  expect(observed.nameFilter).toBe("alpha");
  await render("two");
  expect(observed.nameFilter).toBe("");
  await act(async () => observed.setNameFilter("beta"));
  expect(observed.nameFilter).toBe("beta");
});
