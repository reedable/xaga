import { control, expect, test } from "./fixtures";

test("restores a saved viewport and opens the current article before readiness", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-saved");
  await expect(page.getByText("Saved view", { exact: true })).toBeVisible();
  await expect(page.getByText("Updating…", { exact: true })).toBeVisible();
  const sort = page.getByRole("combobox", { name: "Topic sort" });
  await expect(sort).toHaveText("Sort by most recent");
  await expect(sort).toHaveAttribute("aria-disabled", "true");
  await expect(sort).toHaveAccessibleDescription(/initializing/);
  await page.getByRole("button", { name: "Saved garden row" }).click();
  await expect(page.locator("iframe").first()).toBeVisible();
  await page.getByRole("button", { name: "Stale saved row" }).click();
  await expect(
    page.getByText("This saved article is unavailable.")
  ).toBeVisible();
  await page.evaluate(() =>
    window.dispatchEvent(new Event("capture:finish-startup"))
  );
  await expect(sort).toBeEnabled();
  await expect(sort).toHaveText("Sort by most recent");
  await expect(page.getByText("Saved view", { exact: true })).not.toBeVisible();
});

test("shows an initializing list for a cache miss", async ({ page }) => {
  await page.goto("/?scenario=startup-view-miss");
  await expect(page.getByText("Initializing list…")).toBeVisible();
  await expect(page.getByText("Updating…", { exact: true })).toBeVisible();
  await page.evaluate(() =>
    window.dispatchEvent(new Event("capture:finish-startup"))
  );
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect(page.getByText("Updating…", { exact: true })).not.toBeVisible();
});

test("keeps Read-only above the startup badge and can read saved rows", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-read-only");
  await control(page, "button", "continue-read-only").click();
  await expect(
    control(page, "button", "library-options-trigger")
  ).toBeVisible();
  await expect(page.getByText("Updating…", { exact: true })).not.toBeVisible();
  await expect(page.getByText("Saved view", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Saved garden row" }).click();
  await expect(page.locator("iframe").first()).toBeVisible();
});

test("does not restore a saved startup view when indexing is disabled", async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem("capture-document-indexing", "false")
  );
  await page.goto("/?scenario=startup-view-saved");
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect(page.getByText("Saved view", { exact: true })).not.toBeVisible();
  await expect(page.getByText("Updating…", { exact: true })).not.toBeVisible();
});
