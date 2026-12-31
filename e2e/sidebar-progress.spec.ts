import type { Locator, Page } from "@playwright/test";
import { control, expect, test, waitForCaptureReady } from "./fixtures";

/** Checks that a status is at the bottom of the Sidebar, below its lists. */
async function expectAtSidebarBottom(page: Page, status: Locator) {
  await expect(async () => {
    const box = (await status.boundingBox())!;
    const sidebar = (await page
      .locator("[data-library-toolbar]")
      .boundingBox())!;
    const lists = (await page.getByTestId("sidebar-lists").boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(sidebar.x);
    expect(box.x + box.width).toBeLessThanOrEqual(sidebar.x + sidebar.width);
    expect(box.y).toBeGreaterThanOrEqual(lists.y + lists.height - 1);
    const bottom = page.viewportSize()!.height;
    expect(box.y + box.height).toBeLessThanOrEqual(bottom);
    expect(box.y + box.height).toBeGreaterThan(bottom - 32);
  }).toPass({ timeout: 5_000 });
}

for (const height of [900, 480]) {
  test(`preparing Text Search shows at the bottom of the Sidebar at ${height}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1440, height });
    await page.goto("/?scenario=startup-view-scrolled-match");
    const status = page.getByTestId("model-setup-status");
    await expect(status).toHaveAttribute("data-state", "initializing");
    await expectAtSidebarBottom(page, status);
    await expect(status).toHaveRole("status");

    await page.evaluate(() =>
      window.dispatchEvent(new Event("capture:finish-startup"))
    );
    await expect(status).toHaveCount(0);
    // The lists take the space back.
    await expect(async () => {
      const lists = (await page.getByTestId("sidebar-lists").boundingBox())!;
      expect(lists.y + lists.height).toBeGreaterThanOrEqual(height - 1);
    }).toPass({ timeout: 5_000 });
  });
}

test("the status stays in view at the minimum window height", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 256 });
  await page.goto("/?scenario=startup-view-scrolled");
  const status = page.getByTestId("model-setup-status");
  await expect(status).toBeInViewport({ ratio: 1 });
  // Nothing in the Sidebar shows over it.
  expect(
    await status.evaluate((element) => {
      const { x, y, width, height } = element.getBoundingClientRect();
      return element.contains(
        document.elementFromPoint(x + width / 2, y + height / 2)
      );
    })
  ).toBe(true);
  await page.evaluate(() =>
    window.dispatchEvent(new Event("capture:finish-startup"))
  );
  await expect(status).toHaveCount(0);
  await expect(page.getByTestId("trash")).toBeVisible();
});

test("the toolbar row shows no progress while the saved list is checked", async ({
  page,
}) => {
  await page.goto("/?scenario=startup-view-scrolled");
  await expect(page.getByTestId("model-setup-status")).toBeVisible();
  await expect(
    page.locator("[data-library-toolbar]").getByRole("status")
  ).toHaveCount(0);
});

test("each stage of the model download shows at the bottom of the Sidebar", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.goto("/?scenario=model-download-progress");
  await control(
    page.getByRole("dialog"),
    "button",
    "confirm-model-download"
  ).click();
  const status = page.getByTestId("model-setup-status");
  const progress = status.getByRole("progressbar");
  await expect(progress).toHaveAttribute("aria-valuenow", "50");
  await expectAtSidebarBottom(page, status);
  await expect(status).toHaveAttribute("data-state", "installing");
  await expectAtSidebarBottom(page, status);
  await expect(status).toHaveCount(0);
});

test("the download text fits the narrowest Sidebar with enlarged text", async ({
  page,
}) => {
  await page.goto("/?scenario=model-download-progress");
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "24px";
  });
  await control(
    page.getByRole("dialog"),
    "button",
    "confirm-model-download"
  ).click();
  const status = page.getByTestId("model-setup-status");
  await expect(page.getByTestId("model-transfer-progress")).toBeVisible();
  await expectAtSidebarBottom(page, status);
  expect(
    await status.evaluate(
      (element) => element.scrollWidth <= element.clientWidth
    )
  ).toBe(true);
});

test("an index rebuild shows at the bottom of the Sidebar", async ({
  page,
  context,
}) => {
  await page.goto("/");
  await waitForCaptureReady(page);
  const settings = await context.newPage();
  await settings.goto("/?window=settings&scenario=index-rebuild-progress");
  await waitForCaptureReady(settings);
  await control(settings, "button", "rebuild-index").click();
  await control(settings, "button", "confirm-rebuild-index").click();
  const status = page.getByTestId("index-rebuild-notice");
  await expect(status).toBeVisible();
  await expectAtSidebarBottom(page, status);
  await expect(status).toHaveCount(0);
});

test("a missing model still shows a notification with its action", async ({
  page,
}) => {
  await page.addInitScript(() =>
    sessionStorage.setItem("capture-model-download-prompt", "false")
  );
  await page.goto("/?scenario=model-download-success");
  const notice = page.getByTestId("model-setup-status");
  await expect(notice).toHaveAttribute("data-state", "missing");
  await expect(control(notice, "button", "open-model-download")).toBeEnabled();
  const box = (await notice.boundingBox())!;
  const sidebar = (await page.locator("[data-library-toolbar]").boundingBox())!;
  expect(box.x).toBeGreaterThan(sidebar.x + sidebar.width);
});

test("a failed model download still shows a notification with Retry", async ({
  page,
}) => {
  await page.goto("/?scenario=model-download-failure");
  await control(
    page.getByRole("dialog"),
    "button",
    "confirm-model-download"
  ).click();
  const notice = page.getByTestId("model-setup-status");
  await expect(notice).toHaveAttribute("data-state", "download_failed");
  await expect(notice).toHaveAttribute("data-severity", "warning");
  await expect(control(notice, "button", "open-model-download")).toBeEnabled();
  const box = (await notice.boundingBox())!;
  const sidebar = (await page.locator("[data-library-toolbar]").boundingBox())!;
  expect(box.x).toBeGreaterThan(sidebar.x + sidebar.width);
});
