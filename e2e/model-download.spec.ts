import { control, expect, test } from "./fixtures";

test("declining disables the launch prompt until enabled in Settings", async ({
  page,
}) => {
  const url = "/?scenario=model-download-success";
  await page.goto(url);
  const prompt = page.getByRole("dialog");
  await expect(prompt).toHaveAccessibleDescription(/\S/);
  await control(prompt, "button", "decline-model-download").click();
  await expect(prompt).toBeHidden();
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  await expect(control(page, "button", "open-model-download")).toBeEnabled();

  await page.reload();
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  await expect(control(page, "button", "open-model-download")).toBeEnabled();
  await expect(prompt).toBeHidden();

  await page.goto("/?window=settings");
  const setting = control(page, "switch", "model-download-prompt");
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
  await retry.click();
  await expect(prompt).toHaveAccessibleDescription(/\S/);
  await control(prompt, "button", "confirm-model-download").click();
  await expect(prompt).toBeHidden();
  await expect(search).toBeEnabled();
  await expect(retry).toBeHidden();
  await expect(page.getByRole("progressbar")).toBeHidden();
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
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
