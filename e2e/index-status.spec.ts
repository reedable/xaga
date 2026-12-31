import type { Page } from "@playwright/test";
import {
  control,
  expect,
  selectFilter,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

type Status = { state: string; missing?: string };

/** Changes the index status while the app runs, as a native event does. */
const setIndexStatus = (page: Page, status: Status) =>
  page.evaluate((value) => {
    (
      window as unknown as {
        xagaCapture: { setIndexStatus(value: unknown): void };
      }
    ).xagaCapture.setIndexStatus(value);
  }, status);

const setIndexReadsFail = (page: Page, fail: boolean) =>
  page.evaluate((value) => {
    (
      window as unknown as {
        xagaCapture: { setIndexReadsFail(value: boolean): void };
      }
    ).xagaCapture.setIndexReadsFail(value);
  }, fail);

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

for (const [scenario, problem] of [
  ["index-not-built", "not_built"],
  ["index-failed", "failed"],
]) {
  test(`views explain the index status and collections stay listed: ${scenario}`, async ({
    page,
  }) => {
    await page.goto(`/?scenario=${scenario}`);
    await waitForCaptureReady(page);
    const notice = page
      .getByTestId("index-notice")
      .and(page.locator(":visible"));
    await expect(notice.first()).toHaveAttribute("data-problem", problem);
    await expect(page.getByText("No items", { exact: true })).toHaveCount(0);
    await expect(page.getByTestId("sidebar-index-note")).toHaveAttribute(
      "data-problem",
      problem
    );
    // One cause, one notification, and none from a view or count that could not be read.
    await expect(page.getByTestId("open-error-console")).toHaveCount(0);
    await expect(page.getByTestId("index-unavailable")).toHaveCount(
      problem === "failed" ? 1 : 0
    );

    for (const section of ["feeds", "topics"]) {
      await page.getByTestId(`sidebar-${section}-toggle`).click();
      const rows = page
        .getByTestId(`sidebar-${section}-list`)
        .getByRole("listitem");
      await expect(rows.first()).toBeVisible();
      const count = await rows.count();
      for (const filter of ["unread", "saved", "all"] as const) {
        await selectFilter(page, filter);
        await expect(rows).toHaveCount(count);
      }
    }
    await expect(page.locator("[data-collection-count]")).toHaveCount(0);

    await page.getByTestId("sidebar-sites-toggle").click();
    await expect(
      page.getByTestId("sidebar-sites-list").getByTestId("index-notice")
    ).toHaveAttribute("data-problem", problem);
  });
}

test("a list loads when a preparing index is ready, and stays when the index fails", async ({
  page,
}) => {
  await startCapture(page);
  const list = page.getByTestId("entity-list-scroller");
  const notice = page.getByTestId("index-notice").and(page.locator(":visible"));
  await setIndexStatus(page, { state: "preparing" });
  await expect(notice.first()).toHaveAttribute("data-problem", "preparing");
  await expect(page.getByTestId("sidebar-index-note")).toHaveCount(0);
  await expect(list).toBeVisible();

  // Another list has nothing to show until the index is ready.
  await selectFilter(page, "saved");
  await expect(list).toHaveCount(0);
  await expect(page.getByText("No saved items")).toHaveCount(0);
  await setIndexStatus(page, { state: "ready", missing: "nothing" });
  await expect(list).toBeVisible();
  await expect(notice).toHaveCount(0);

  await setIndexStatus(page, { state: "failed" });
  await expect(notice.first()).toHaveAttribute("data-problem", "failed");
  await expect(list).toBeVisible();
  await expect(page.getByTestId("index-unavailable")).toHaveCount(1);
  await expect(page.getByTestId("open-error-console")).toHaveCount(0);
});

test("an unfinished build is reported only where the missing part matters", async ({
  page,
}) => {
  await startCapture(page);
  const listNotice = page
    .getByTestId("index-notice")
    .and(page.locator(":visible"));
  await setIndexStatus(page, { state: "ready", missing: "vectors" });
  await expect(page.getByTestId("sidebar-index-note")).toHaveCount(0);
  await expect(listNotice).toHaveCount(0);
  await page.getByTestId("sidebar-topics-toggle").click();
  await page
    .getByTestId("sidebar-topics-list")
    .getByRole("button", { name: "Everyday discoveries" })
    .click();
  await expect(listNotice).toHaveAttribute("data-problem", "incomplete");

  await page.getByTestId("all-items").first().click();
  await expect(listNotice).toHaveCount(0);
  await setIndexStatus(page, { state: "ready", missing: "rows" });
  await expect(listNotice).toHaveAttribute("data-problem", "incomplete");
  await expect(page.getByTestId("sidebar-index-note")).toBeVisible();
});

test("a failed read keeps the list, offers Retry, and makes one notification", async ({
  page,
}) => {
  await startCapture(page);
  await setIndexReadsFail(page, true);
  await selectFilter(page, "saved");
  const error = page.getByTestId("read-error").and(page.locator(":visible"));
  await expect(error).toBeVisible();
  const notification = page.getByTestId("open-error-console");
  await expect(notification).toHaveCount(1);
  await page.getByTestId("dismiss-notification").click();
  await expect(notification).toHaveCount(0);

  await setIndexReadsFail(page, false);
  await control(page, "button", "retry-read").click();
  await expect(error).toHaveCount(0);
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
});
