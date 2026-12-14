import {
  waitForCaptureReady,
  test,
  expect,
  startCapture,
  articleButton,
  control,
  setSidebarVisible,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";
const wood = "Making room for a workshop";

test("combines text and tag pills with keyboard removal and direct annotation assignments", async ({
  page,
}) => {
  await startCapture(page);
  await control(page, "button", "filter-all").click();
  const input = page.getByTestId("filter-items").getByRole("combobox");
  await input.fill("garden");
  await control(page, "button", "filter-all").click();
  await expect(input).toHaveValue("garden");
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, water)).toHaveCount(0);
  await input.fill("Out");
  await page.getByRole("option", { name: "Outdoors", exact: true }).waitFor();
  await input.press("ArrowDown");
  await input.press("Enter");
  await expect(input).toHaveValue("");
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, wood)).toHaveCount(0);
  await input.fill("absent");
  await expect(articleButton(page, garden)).toHaveCount(0);
  await input.fill("garden");
  await expect(articleButton(page, garden)).toBeVisible();
  await input.fill("Proj");
  await page.getByRole("option", { name: "Projects", exact: true }).click();
  await expect(articleButton(page, garden)).toHaveCount(0);
  await expect(articleButton(page, wood)).toHaveCount(0);
  await input.press("Backspace");
  await expect(articleButton(page, garden)).toBeVisible();
  await input.press("Backspace");
  await expect(articleButton(page, water)).toBeVisible();
  await input.fill("Proj");
  await page.getByRole("option", { name: "Projects", exact: true }).click();
  await expect(articleButton(page, wood)).toBeVisible();
  await expect(
    page.getByRole("button", { name: /^Begin with one question/ })
  ).toBeVisible();
  await expect(articleButton(page, garden)).toHaveCount(0);
  await input.fill("workshop");
  const pill = page.getByRole("button", { name: "Projects", exact: true });
  await pill.focus();
  await pill.press("Delete");
  await expect(input).toHaveValue("workshop");
  await expect(pill).toHaveCount(0);
  await expect(articleButton(page, wood)).toBeVisible();
});

test("retains Feed, Topic and Site scope and their active reading filter", async ({
  page,
}) => {
  await startCapture(page);
  await setSidebarVisible(page, false);
  const input = page.getByTestId("filter-items").getByRole("combobox");
  for (const collection of [
    "Field notes",
    "Everyday discoveries",
    "fieldnotes.example",
  ]) {
    await control(page, "combobox", "collection-selector").click();
    await page
      .getByRole("option", { name: collection, exact: true })
      .first()
      .click();
    await page.keyboard.press("Escape");
    await input.fill("Out");
    await page.getByRole("option", { name: "Outdoors", exact: true }).click();
    await expect(
      control(page, "combobox", "collection-selector")
    ).toContainText(collection);
    await expect(control(page, "button", "filter-unread")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    await expect(articleButton(page, garden)).toBeVisible();
    await expect(articleButton(page, water)).toHaveCount(0);
    await control(page, "button", "filter-saved").click();
    await expect(articleButton(page, garden)).toBeVisible();
    await expect(articleButton(page, water)).toHaveCount(0);
    await input.press("Backspace");
    await control(page, "button", "filter-unread").click();
  }
});

test("allows collection tag filtering in a read-only library", async ({
  page,
}) => {
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await waitForCaptureReady(page);
  await control(page, "button", "filter-all").click();
  const input = page.getByTestId("filter-items").getByRole("combobox");
  await input.fill("Out");
  await page.getByRole("option", { name: "Outdoors", exact: true }).click();
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, water)).toHaveCount(0);
  await expect(control(page, "button", "mark-all-read")).toBeDisabled();
});
