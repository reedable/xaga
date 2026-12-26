import { expect, test, waitForCaptureReady } from "./fixtures";

test("without the search model, a healthy index still serves Sites and counts", async ({
  page,
}) => {
  await page.addInitScript(() =>
    sessionStorage.setItem("capture-model-download-prompt", "false")
  );
  await page.goto("/?scenario=model-download-failure");
  await waitForCaptureReady(page);
  await expect(page.getByTestId("model-setup-status")).toHaveAttribute(
    "data-state",
    "missing"
  );
  await expect(
    page
      .getByTestId("entity-list-scroller")
      .getByRole("button", { name: /A garden for every season/ })
  ).toBeVisible();
  await expect(page.locator("[data-collection-count]").first()).toBeVisible();
  await page.getByTestId("sidebar-sites-toggle").click();
  await expect(
    page
      .getByTestId("sidebar-sites-list")
      .locator("[data-collection-count]")
      .first()
  ).toBeVisible();
});

for (const scenario of ["index-not-built", "index-failed"]) {
  test(`Feeds stay listed, without counts, when the index is unavailable: ${scenario}`, async ({
    page,
  }) => {
    await page.goto(`/?scenario=${scenario}`);
    await waitForCaptureReady(page);
    await page.getByTestId("sidebar-feeds-toggle").click();
    await expect(
      page.getByTestId("sidebar-feeds-list").getByRole("button").first()
    ).toBeVisible();
    await expect(page.locator("[data-collection-count]")).toHaveCount(0);
  });
}
