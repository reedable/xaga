import type { Page } from "@playwright/test";
import {
  selectFilter,
  control,
  expect,
  openArticle,
  reader,
  test,
} from "./fixtures";

const garden = "A garden for every season";

async function chooseView(page: Page, controlId: string, value: string) {
  await page.getByTestId(controlId).getByRole("combobox").click();
  await page
    .getByRole("option")
    .and(page.locator(`[data-value="${value}"]`))
    .click();
}

test("Feed defaults follow the opening context and temporary choices stay in the reading pane", async ({
  page,
}) => {
  await page.goto("/?scenario=feed-article-view");
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  await selectFilter(page, "all");
  await control(page, "button", "sidebar-feeds-toggle").click();
  const feeds = control(page, "list", "sidebar-feeds-list");
  const fieldNotes = feeds.getByRole("button", {
    name: "Field notes",
    exact: true,
  });
  const gardenNotes = feeds.getByRole("button", {
    name: "Garden notes",
    exact: true,
  });
  const edit = control(page, "button", "edit-collection");
  const dialog = page.getByRole("dialog");
  const paneView = page.locator('input[name="article-view"]');
  const feedView = dialog.locator('input[name="feed-article-view"]');
  const article = reader(page).locator("article");

  await fieldNotes.click();
  await openArticle(page, garden);
  await expect(paneView).toHaveValue("reader");
  const body = await article.innerText();

  await edit.click();
  await expect(feedView).toHaveValue("");
  await chooseView(page, "feed-article-view", "summary");
  await dialog.locator('button[type="submit"]').click();
  await expect(dialog).toBeHidden();
  await expect(paneView).toHaveValue("summary");
  await expect(article).not.toHaveText(body);

  await chooseView(page, "article-view", "reader");
  await expect(article).toHaveText(body);

  const viewControl = page.getByTestId("article-view").getByRole("combobox");
  const reload = control(page.getByTestId("article-pane"), "button", "refresh");
  await reload.focus();
  await page.keyboard.press("Shift+Tab");
  await expect(viewControl).toBeFocused();
  await expect(viewControl).toHaveCSS("outline-style", "solid");
  await expect(viewControl).toHaveAccessibleName(/\S/);
  await expect(paneView).toHaveCSS("opacity", "0");
  const modeIcon = viewControl.locator('svg[aria-hidden="true"]');
  await expect(modeIcon).toBeHidden();

  await page.setViewportSize({ width: 1000, height: 600 });
  await expect(page.getByTestId("article-pane")).toHaveAttribute(
    "data-presentation",
    "inline"
  );
  await expect(page.getByTestId("article-actions")).toBeVisible();
  await expect(modeIcon).toBeHidden();

  await page.setViewportSize({ width: 320, height: 600 });
  const address = page.locator('input[name="article-url"]');
  await expect(address).toBeInViewport({ ratio: 1 });
  await expect(reload).toBeInViewport({ ratio: 1 });
  await expect(viewControl).toBeInViewport({ ratio: 1 });
  await expect(modeIcon).toBeVisible();
  await viewControl.press("Enter");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Enter");
  await expect(viewControl).toBeFocused();
  await expect(paneView).toHaveValue("summary");
  await expect(article).not.toHaveText(body);
  await page.setViewportSize({ width: 1440, height: 900 });

  await gardenNotes.click();
  await openArticle(page, garden);
  await expect(paneView).toHaveValue("reader");
  await control(page, "button", "back").click();
  await expect(paneView).toHaveValue("summary");
  await control(page, "button", "forward").click();
  await expect(paneView).toHaveValue("reader");

  await control(page, "button", "all-items").click();
  await openArticle(page, garden);
  await expect(paneView).toHaveValue("reader");

  await fieldNotes.click();
  await edit.click();
  await expect(feedView).toHaveValue("summary");
  await chooseView(page, "feed-article-view", "");
  await dialog.locator('button[type="submit"]').click();
  await expect(dialog).toBeHidden();
  await openArticle(page, garden);
  await expect(paneView).toHaveValue("reader");
});

test("Read-only libraries allow a temporary view but disable editing Feed defaults", async ({
  page,
}) => {
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  await control(page, "button", "sidebar-feeds-toggle").click();
  await control(page, "list", "sidebar-feeds-list")
    .getByRole("button", { name: "Field notes", exact: true })
    .click();
  await control(page, "button", "edit-collection").click();
  const dialog = page.getByRole("dialog");
  await expect(
    dialog.getByTestId("feed-article-view").getByRole("combobox")
  ).toHaveAttribute("aria-disabled", "true");
  await expect(dialog.locator('button[type="submit"]')).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await openArticle(page, garden);
  const view = page.locator('input[name="article-view"]');
  const initialView = await view.inputValue();
  const nextView = initialView === "reader" ? "summary" : "reader";
  await chooseView(page, "article-view", nextView);
  await expect(view).toHaveValue(nextView);
});
