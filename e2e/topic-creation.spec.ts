import {
  waitForCaptureReady,
  articleButton,
  control,
  expect,
  test,
} from "./fixtures";
import type { Page } from "@playwright/test";

const existing = "Everyday discoveries";
const garden = "A garden for every season";
const water = "Following the water";
const warning = (page: Page) =>
  control(page, "dialog", "similar-topics-warning");
const title = (page: Page) => control(page, "textbox", "topic-title");
const topics = (page: Page) => control(page, "list", "sidebar-topics-list");

async function start(page: Page, scenario = "") {
  await page.goto(scenario ? `/?scenario=${scenario}` : "/");
  if (scenario === "read-only") {
    await control(page, "button", "continue-read-only").click();
  }
  await waitForCaptureReady(page);
  await control(page, "button", "sidebar-topics-toggle").click();
}

async function startDraft(page: Page, draft: string) {
  await control(page, "button", "add-topic").click();
  await title(page).fill(draft);
}

test("a similar Topic can be opened without saving or changing it", async ({
  page,
}) => {
  await start(page);
  await startDraft(page, existing);
  await control(page, "button", "save").click();
  const match = control(warning(page), "button", "open-similar-topic");
  await expect(match).toHaveCount(1);
  await expect(match).toContainText(existing);
  await match.click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(
    topics(page).getByRole("button", { name: existing, exact: true })
  ).toHaveCount(1);
  await expect(articleButton(page, garden)).toBeVisible();
  await expect(articleButton(page, water)).toHaveCount(0);
});

test("dismissing or revising a warning keeps the draft and rechecks edited text", async ({
  page,
}) => {
  await start(page);
  await startDraft(page, existing);
  const description = control(page, "textbox", "topic-description");
  await description.fill("Field observations");
  const save = control(page, "button", "save");
  await save.click();
  await expect(warning(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(title(page)).toHaveValue(existing);
  await expect(description).toHaveValue("Field observations");
  await save.click();
  await control(warning(page), "button", "revise-topic").click();
  await title(page).fill("Field sketches");
  await save.click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(
    topics(page).getByRole("button", { name: "Field sketches", exact: true })
  ).toHaveCount(1);
  await expect(
    topics(page).getByRole("button", { name: existing, exact: true })
  ).toHaveCount(1);
});

test("an unavailable similarity check requires explicit confirmation", async ({
  page,
}) => {
  const draft = "An unindexed draft";
  await start(page, "topic-check-unavailable");
  await startDraft(page, draft);
  const save = control(page, "button", "save");
  await save.click();
  await expect(warning(page)).toBeVisible();
  await expect(
    control(warning(page), "button", "open-similar-topic")
  ).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(title(page)).toHaveValue(draft);
  await expect(
    topics(page).getByRole("button", { name: draft, exact: true })
  ).toHaveCount(0);
  await save.click();
  await control(warning(page), "button", "create-topic-anyway").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(
    topics(page).getByRole("button", { name: draft, exact: true })
  ).toHaveCount(1);
});

test("a failed save after confirmation leaves the draft available for retry", async ({
  page,
}) => {
  await start(page, "topic-save-failure");
  await startDraft(page, existing);
  const save = control(page, "button", "save");
  await save.click();
  await control(warning(page), "button", "create-topic-anyway").click();
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(title(page)).toHaveValue(existing);
  await expect(save).toBeEnabled();
  await save.click();
  await control(warning(page), "button", "create-topic-anyway").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(
    topics(page).getByRole("button", { name: existing, exact: true })
  ).toHaveCount(2);
});

test("read-only libraries refuse Topic creation", async ({ page }) => {
  await start(page, "read-only");
  await expect(control(page, "button", "add-topic")).toBeDisabled();
});
