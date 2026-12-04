import { waitForCaptureReady, control, expect, test } from "./fixtures";

test("declining turns off indexing for the library until re-enabled in Settings", async ({
  page,
}) => {
  const url = "/?scenario=model-download-success";
  await page.goto(url);
  const prompt = page.getByRole("dialog");
  await expect(prompt).toHaveAccessibleDescription(/\S/);
  await control(prompt, "button", "decline-model-download").click();
  await expect(prompt).toBeHidden();
  await waitForCaptureReady(page);
  await expect(control(page, "button", "search")).toHaveCount(0);

  await page.reload();
  await waitForCaptureReady(page);
  await expect(control(page, "button", "open-model-download")).toHaveCount(0);
  await expect(prompt).toBeHidden();

  await page.goto("/?window=settings");
  const setting = page.locator('input[name="document-indexing"]');
  await expect(setting).toBeEnabled();
  await expect(setting).not.toBeChecked();
  await setting.check();
  await expect(setting).toBeChecked();
  await page.goto(url);
  await expect(prompt).toBeVisible();
});

test("an attempt and retry each require confirmation and success enables features in session", async ({
  page,
}) => {
  await page.goto("/?scenario=model-download-failure");
  const search = control(page, "button", "search");
  const prompt = page.getByRole("dialog");
  await control(prompt, "button", "confirm-model-download").click();
  await expect(prompt).toBeHidden();
  const retry = control(page, "button", "open-model-download");
  await expect(retry).toBeEnabled();
  await expect(search).toBeDisabled();
  const status = page.getByTestId("model-setup-status");
  await status.locator("summary").click();
  await expect(
    status.getByText("Fixture model checksum rejection", { exact: true })
  ).toBeVisible();
  await control(status, "button", "model-diagnostics").click();
  const diagnostics = page.getByRole("dialog");
  await expect(diagnostics).toContainText("model:checksum");
  await control(diagnostics, "button", "close").click();
  await retry.click();
  await expect(prompt).toHaveAccessibleDescription(/\S/);
  await control(prompt, "button", "confirm-model-download").click();
  await expect(prompt).toBeHidden();
  await expect(search).toBeEnabled();
  await expect(retry).toBeHidden();
  await expect(page.getByRole("progressbar")).toBeHidden();
  await waitForCaptureReady(page);
});

test("read-only startup waits for the library choice before prompting", async ({
  page,
}) => {
  await page.goto("/?scenario=model-download-read-only");
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(control(dialog, "button", "confirm-model-download")).toHaveCount(
    0
  );
  await control(dialog, "button", "continue-read-only").click();
  await expect(
    control(dialog, "button", "confirm-model-download")
  ).toBeVisible();
  await control(dialog, "button", "decline-model-download").click();
  await expect(dialog).toBeHidden();
  await expect(control(page, "button", "open-model-download")).toBeEnabled();

  await page.reload();
  await control(dialog, "button", "continue-read-only").click();
  await expect(
    control(dialog, "button", "confirm-model-download")
  ).toBeVisible();
});

test("a failed installed checksum blocks normal startup", async ({ page }) => {
  await page.goto("/?scenario=model-download-invalid");
  await expect(page.getByRole("dialog")).toHaveAccessibleDescription(/\S/);
  await expect(page.locator("html")).not.toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  await expect(control(page, "button", "open-model-download")).toHaveCount(0);
});

test("transfer progress and validation remain separate from installation and readiness", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.goto("/?scenario=model-download-progress");
  await control(
    page.getByRole("dialog"),
    "button",
    "confirm-model-download"
  ).click();
  const search = control(page, "button", "search");
  const status = page.getByTestId("model-setup-status");
  const progress = status.getByRole("progressbar");
  await expect(progress).toBeVisible();
  await expect(progress).not.toHaveAttribute("aria-valuenow");
  await expect(search).toBeDisabled();
  await expect(progress).toHaveAttribute("aria-valuenow", "50");
  await expect(page.getByTestId("model-transfer-progress")).toContainText(
    "4,096"
  );
  const transfer = await status.textContent();
  await expect(status).toHaveAttribute("data-state", "validating");
  await expect(status).not.toHaveText(transfer!);
  await expect(search).toBeDisabled();
  const validation = await status.textContent();
  await expect(status).toHaveAttribute("data-state", "installing");
  await expect(status).not.toHaveText(validation!);
  await expect(search).toBeDisabled();
  await expect(search).toBeEnabled();
  await expect(status).toBeHidden();
});

test("service startup failure remains visible after transfer and installation", async ({
  page,
}) => {
  await page.goto("/?scenario=model-download-startup-failure");
  await control(
    page.getByRole("dialog"),
    "button",
    "confirm-model-download"
  ).click();
  const status = page.getByTestId("model-setup-status");
  await expect(status).toHaveAttribute("data-state", "unavailable");
  await status.locator("summary").click();
  await expect(
    status.getByText("Fixture embedding service startup failure", {
      exact: true,
    })
  ).toBeVisible();
  await expect(control(page, "button", "search")).toBeDisabled();
});

test("account contention leaves a confirmed retry available", async ({
  page,
}) => {
  await page.goto("/?scenario=model-download-busy");
  await control(
    page.getByRole("dialog"),
    "button",
    "confirm-model-download"
  ).click();
  await expect(page.getByTestId("model-setup-status")).toHaveAttribute(
    "data-state",
    "download_busy"
  );
  await control(page, "button", "open-model-download").click();
  await control(
    page.getByRole("dialog"),
    "button",
    "confirm-model-download"
  ).click();
  await expect(control(page, "button", "search")).toBeEnabled();
});
