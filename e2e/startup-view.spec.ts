import { control, expect, selectFilter, test } from "./fixtures";

async function finishStartup(page: import("@playwright/test").Page) {
  await page.evaluate(() =>
    window.dispatchEvent(new Event("capture:finish-startup"))
  );
}

test("restores the last viewport and opens the current article before readiness", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-saved");
  await expect(page.getByTestId("restored-list-scroller")).toBeVisible();
  await expect(page.getByTestId("model-setup-status")).toBeVisible();
  const sort = control(page, "button", "topic-sort");
  const relevant = control(page, "menuitemradio", "topic-sort-similarity");
  const recent = control(page, "menuitemradio", "topic-sort-timestamp");
  await sort.click();
  await expect(recent).toBeChecked();
  await expect(relevant).toBeDisabled();
  await expect(relevant).toHaveAccessibleDescription(/\S/);
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Stale saved row" }).click();
  await expect(
    page.getByText("This saved article is unavailable.")
  ).toBeVisible();
  await page.getByRole("button", { name: "Saved garden row" }).click();
  await expect(page.locator("iframe").first()).toBeVisible();
  const reader = await page.getByTestId("entry-reader").elementHandle();
  await finishStartup(page);
  // The live list replaces the changed one by itself.
  await expect(page.getByTestId("restored-list-scroller")).toHaveCount(0);
  await sort.click();
  await expect(relevant).toBeEnabled();
  await expect(relevant).toHaveAccessibleDescription("");
  await expect(recent).toBeChecked();
  await page.keyboard.press("Escape");
  await expect(
    page
      .getByTestId("entity-list-scroller")
      .getByRole("button", { name: /A garden for every season/ })
  ).toHaveClass(/Mui-selected/);
  expect(
    await page
      .getByTestId("entry-reader")
      .evaluate((node, previous) => node === previous, reader)
  ).toBe(true);
});

test("shows an initializing list for a cache miss", async ({ page }) => {
  await page.goto("/?scenario=startup-view-miss");
  await expect(page.getByText("Initializing list…")).toBeVisible();
  await expect(page.getByTestId("model-setup-status")).toBeVisible();
  await finishStartup(page);
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect(page.getByText("Updating…", { exact: true })).not.toBeVisible();
});

test("keeps Read-only and can read restored rows", async ({ page }) => {
  await page.goto("/?scenario=startup-view-read-only");
  await control(page, "button", "continue-read-only").click();
  await expect(
    control(page, "button", "library-options-trigger")
  ).toBeVisible();
  await expect(page.getByTestId("restored-list-scroller")).toBeVisible();
  await page.getByRole("button", { name: "Saved garden row" }).click();
  await expect(page.locator("iframe").first()).toBeVisible();
  await finishStartup(page);
  await expect(page.getByTestId("restored-list-scroller")).toHaveCount(0);
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect(
    control(page, "button", "library-options-trigger")
  ).toBeVisible();
  await expect(page.getByTestId("entry-reader")).toBeVisible();
});

test("does not restore the last list when indexing is disabled", async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem("capture-document-indexing", "false")
  );
  await page.goto("/?scenario=startup-view-saved");
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect(page.getByTestId("restored-list-scroller")).toHaveCount(0);
});

test("replaces a matching list with the live list without a notice and keeps focus", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-match");
  const restored = page.getByTestId("restored-list-scroller");
  const row = page.getByRole("button", { name: /A garden for every season/ });
  await expect(row).toHaveClass(/Mui-selected/);
  await expect(page.getByTestId("model-setup-status")).toBeVisible();
  // Nothing in the list says that it was restored.
  await expect(
    page.locator("#entity-list-column").getByRole("status")
  ).toHaveCount(0);
  await row.focus();
  await finishStartup(page);
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect(restored).toHaveCount(0);
  await expect(page.getByText("Updating…", { exact: true })).not.toBeVisible();
  await expect(row).toHaveClass(/Mui-selected/);
  await expect(row).toBeFocused();
});

test("keeps the scroll position when a matching list becomes the live list", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-scrolled-match");
  const restored = page.getByTestId("restored-list-scroller");
  await expect
    .poll(() => restored.evaluate((node) => node.scrollHeight))
    .toBeGreaterThan(2000);
  await restored.evaluate((node) => {
    node.scrollTop = 555;
  });
  const row = page.getByRole("button", { name: /^Viewport row 20\b/ });
  await expect(row).toBeVisible();
  const before = (await row.boundingBox())!;
  await finishStartup(page);
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect
    .poll(async () => Math.abs((await row.boundingBox())!.y - before.y))
    .toBeLessThanOrEqual(1);
});

test("a restored list without rows shows the message of an empty list", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-empty");
  const list = page.locator("#entity-list-column");
  await expect(page.getByTestId("model-setup-status")).toBeVisible();
  await expect(list.getByText("No unread items")).toBeVisible();
  await finishStartup(page);
  await expect(page.getByTestId("list-footer")).toBeVisible();
  await expect(list.getByText("No unread items")).toBeVisible();
});

test("keeps the restored rows and offers Retry after a failed check", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-retry");
  await expect(page.getByTestId("restored-list-scroller")).toBeVisible();
  await finishStartup(page);
  await expect(page.getByText("Live list unavailable")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Saved garden row" })
  ).toBeVisible();
  await page.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(page.getByTestId("restored-list-scroller")).toHaveCount(0);
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect(page.getByText("Live list unavailable")).not.toBeVisible();
});

for (const change of ["collection", "filter"] as const) {
  test(`discards the pending check after changing the ${change}`, async ({
    page,
  }) => {
    await page.goto("/?scenario=startup-view-delayed");
    await expect(page.getByTestId("restored-list-scroller")).toBeVisible();
    await finishStartup(page);
    await expect(page.locator("html")).toHaveAttribute(
      "data-startup-query-pending",
      "true"
    );
    if (change === "collection")
      await page.getByText("All Items", { exact: true }).first().click();
    else await selectFilter(page, "unread");
    await page.evaluate(() =>
      window.dispatchEvent(new Event("capture:release-startup-query"))
    );
    await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
    await expect(page.getByTestId("restored-list-scroller")).toHaveCount(0);
  });
}

test("a changed list keeps the scroll anchor", async ({ page }) => {
  await page.goto("/?scenario=startup-view-scrolled");
  await page.addStyleTag({
    content:
      '[data-testid="restored-list-scroller"], [data-testid="entity-list-scroller"] { max-height: 180px; }',
  });
  const saved = page.getByTestId("restored-list-scroller");
  const live = page.getByTestId("entity-list-scroller");
  // The anchor is the first row clear of the pinned date heading. The live list
  // shows it in the same place.
  const firstVisibleTitle = (scroller: typeof saved, clearOfHeading = false) =>
    scroller.evaluate((node, clear) => {
      const viewport = node.getBoundingClientRect();
      const top = clear
        ? (node.querySelector("h3")?.getBoundingClientRect().bottom ??
          viewport.top)
        : viewport.top;
      return [...node.querySelectorAll(".MuiListItemButton-root")]
        .find((row) => row.getBoundingClientRect().bottom > top + 1)
        ?.querySelector(".MuiListItemText-primary")?.textContent;
    }, clearOfHeading);
  await expect(saved).toBeVisible();
  await expect.poll(() => firstVisibleTitle(saved)).toBe("Previous title");
  // The virtual list first renders one row to measure it, before it can scroll.
  await expect
    .poll(() => saved.evaluate((node) => node.scrollHeight - node.clientHeight))
    .toBeGreaterThanOrEqual(540);
  await saved.evaluate((node) => {
    node.scrollTop = 540;
  });
  await expect.poll(() => firstVisibleTitle(saved)).toMatch(/^Viewport row /);
  const anchor = await firstVisibleTitle(saved, true);
  await finishStartup(page);
  await expect.poll(() => firstVisibleTitle(live, true)).toBe(anchor);
});

test("keeps the other rows in place when the first one in view has left the list", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-scrolled-left");
  const saved = page.getByTestId("restored-list-scroller");
  await expect
    .poll(() => saved.evaluate((node) => node.scrollHeight))
    .toBeGreaterThan(2000);
  await saved.evaluate((node) => {
    node.scrollTop = 555;
  });
  const left = page.getByRole("button", { name: /^Viewport row 15\b/ });
  // Put that row first in view, whatever the height of a row.
  await expect(left).toBeVisible();
  const offset = (await left.boundingBox())!.y - (await saved.boundingBox())!.y;
  await saved.evaluate((node, offset) => {
    node.scrollTop += offset + 10;
  }, offset);
  const next = page.getByRole("button", { name: /^Viewport row 16\b/ });
  await expect(left).toBeInViewport();
  const before = (await next.boundingBox())!;
  await finishStartup(page);
  await expect(saved).toHaveCount(0);
  await expect(left).toHaveCount(0);
  await expect
    .poll(async () => Math.abs((await next.boundingBox())!.y - before.y))
    .toBeLessThanOrEqual(1);
});
