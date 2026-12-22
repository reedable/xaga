import { expect, test, waitForCaptureReady } from "./fixtures";

// A row's actions button replaces its count and sits inside the selected pill.
// Its circle must keep the same inset from the pill's right end as from its top
// and bottom, or it merges into the sidebar background and looks cut off.
test("row actions sit evenly inside the row's pill for every kind of row", async ({
  page,
}) => {
  await page.goto("/?scenario=refresh-many-failures");
  await waitForCaptureReady(page);
  for (const section of ["feeds", "topics", "tags", "sites"]) {
    const toggle = page.getByTestId(`sidebar-${section}-toggle`);
    if (
      (await toggle.count()) &&
      (await toggle.getAttribute("aria-expanded")) !== "true"
    )
      await toggle.click();
  }
  const rows = await page.locator("[data-row-action]").evaluateAll((buttons) =>
    buttons.map((button) => {
      const row = button.closest("[class*='_Row_']")!;
      const pill = row
        .querySelector(".MuiListItemButton-root")!
        .getBoundingClientRect();
      const circle = button.querySelector("svg")!.getBoundingClientRect();
      return {
        label: button.getAttribute("aria-label"),
        right: pill.right - circle.right,
        vertical: (pill.height - circle.height) / 2,
      };
    })
  );
  expect(rows.length).toBeGreaterThan(5);
  for (const row of rows) {
    expect(Math.abs(row.right - row.vertical), row.label ?? "").toBeLessThan(
      1.5
    );
  }
});
