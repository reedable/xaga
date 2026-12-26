import type { BrowserContext, Page } from "@playwright/test";
import {
  articleButton,
  control,
  expect,
  openArticle,
  selectFilter,
  setSidebarVisible,
  startCapture,
  test,
} from "./fixtures";

const garden = "A garden for every season";
const water = "Following the water";

/** Imports articles from another window, as the File menu does outside the page. */
async function importArticles(
  context: BrowserContext,
  dates: Record<string, string>
) {
  const other = await context.newPage();
  await other.goto("/?window=settings");
  await other.evaluate(
    (value) => localStorage.setItem("capture-imports", JSON.stringify(value)),
    dates
  );
  await other.close();
}

const headings = (page: Page) =>
  page.getByTestId("entity-list-scroller").getByRole("heading", { level: 3 });

test("Imported is always listed between All Items and Trash", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "all");
  const tops = await Promise.all(
    ["all-items", "imported", "trash"].map(async (id) => {
      const box = await control(page, "button", id).boundingBox();
      return box!.y;
    })
  );
  expect(tops).toEqual([...tops].sort((a, b) => a - b));

  await control(page, "button", "imported").click();
  await expect(control(page, "button", "imported")).toHaveAttribute(
    "aria-current",
    /.+/
  );
  await expect(page.getByText("No imported articles")).toBeVisible();

  await setSidebarVisible(page, false);
  const selector = control(page, "combobox", "collection-selector");
  await expect(selector).toHaveText("Imported");
  await selector.click();
  await expect(page.getByRole("option").first()).toHaveText("All Items");
  await expect(page.getByRole("option").nth(1)).toHaveText("Imported");
  await expect(page.getByRole("option").nth(2)).toHaveText("Trash");
});

test("an open Imported list shows each import when it ends, latest first", async ({
  page,
  context,
}) => {
  await page.clock.install({ time: new Date("2026-12-26T12:00:00Z") });
  await startCapture(page);
  await selectFilter(page, "all");
  await control(page, "button", "imported").click();
  await expect(page.getByText("No imported articles")).toBeVisible();

  await importArticles(context, { garden: "2026-12-24T10:00:00.000Z" });
  await expect(headings(page)).toHaveText(["Thursday, December 24"]);

  await importArticles(context, {
    garden: "2026-12-24T10:00:00.000Z",
    water: "2026-12-26T10:00:00.000Z",
  });
  await expect(headings(page)).toHaveText(["Today", "Thursday, December 24"]);

  // Importing an article again moves it and does not list it twice.
  await importArticles(context, {
    garden: "2026-12-26T11:00:00.000Z",
    water: "2026-12-26T10:00:00.000Z",
  });
  await expect(headings(page)).toHaveText(["Today"]);
  const first = (await articleButton(page, garden).boundingBox())!;
  const second = (await articleButton(page, water).boundingBox())!;
  expect(first.y).toBeLessThan(second.y);
});

test("an article in Trash leaves Imported until it is restored", async ({
  page,
  context,
}) => {
  await importArticles(context, { garden: "2026-12-24T10:00:00.000Z" });
  await startCapture(page);
  await selectFilter(page, "all");
  await control(page, "button", "imported").click();
  await openArticle(page, garden);
  await control(page, "button", "share").click();
  await control(page, "menuitem", "move-article-to-trash").click();
  const restore = control(page, "button", "restore-article");
  await expect(restore).toBeVisible();

  await control(page, "button", "trash").click();
  await control(page, "button", "imported").click();
  await expect(page.getByText("No imported articles")).toBeVisible();
  await control(page, "button", "trash").click();
  await articleButton(page, garden).click();
  await restore.click();
  await expect(restore).toHaveCount(0);
  await control(page, "button", "imported").click();
  await expect(articleButton(page, garden)).toBeVisible();
});
