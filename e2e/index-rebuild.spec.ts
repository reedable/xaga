import { control, expect, test, waitForCaptureReady } from "./fixtures";

test("canceling the warning keeps the index", async ({ page }) => {
  await page.goto("/?window=settings");
  await waitForCaptureReady(page);
  const rebuild = control(page, "button", "rebuild-index");
  await rebuild.click();
  await expect(page.getByTestId("index-rebuild-estimate")).toBeVisible();
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByTestId("index-rebuild-estimate")).toHaveCount(0);
  await expect(page.getByTestId("index-rebuild-progress")).toHaveCount(0);
  await expect(rebuild).toBeEnabled();
});

test("a rebuild shows its progress in both windows and then ends", async ({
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

  const progress = settings.getByTestId("index-rebuild-progress");
  await expect(progress).toHaveAttribute("data-state", "rows");
  await expect(control(settings, "button", "rebuild-index")).toBeDisabled();
  await expect(page.getByTestId("index-rebuild-notice")).toBeVisible();
  await expect(progress).toHaveAttribute("data-state", "vectors");
  await expect(page.getByTestId("index-rebuild-notice")).toHaveCount(0);
  await expect(progress).toHaveCount(0);
  await expect(control(settings, "button", "rebuild-index")).toBeEnabled();
});

test("a failed rebuild is reported in both windows and can be tried again", async ({
  page,
  context,
}) => {
  await page.goto("/");
  await waitForCaptureReady(page);
  const settings = await context.newPage();
  await settings.goto("/?window=settings&scenario=index-rebuild-failure");
  await waitForCaptureReady(settings);
  const rebuild = control(settings, "button", "rebuild-index");
  await rebuild.click();
  await control(settings, "button", "confirm-rebuild-index").click();

  const notice = page.getByTestId("index-rebuild-notice");
  await expect(notice).toHaveAttribute("data-severity", "warning");
  await expect(rebuild).toHaveAccessibleDescription(/\S/);
  await rebuild.click();
  await control(settings, "button", "confirm-rebuild-index").click();
  await expect(notice).toHaveCount(0);
  await expect(rebuild).toBeEnabled();
});
