import {
  articleButton,
  control,
  expect,
  openFilterPanel,
  startCapture,
  test,
  chooseLibraryTag,
} from "./fixtures";
import type { Locator, Page } from "@playwright/test";

const workshop = "Making room for a workshop";

const listRows = (page: Page) =>
  page.getByTestId("entity-list-scroller").getByRole("button");

const topic = (page: Page, title: string) =>
  page
    .getByTestId("sidebar-lists")
    .getByRole("button", { name: title, exact: true });

const countOf = (collection: Locator) =>
  // The count sits beside the row's button.
  collection.locator("..").locator("[data-collection-count]");

test("a tag narrows the Sidebar to the Collections that hold it", async ({
  page,
}, testInfo) => {
  await startCapture(page);
  await openFilterPanel(page);
  const library = await chooseLibraryTag(page, "proj", "Projects");

  const allItems = control(page, "button", "all-items");
  await expect(countOf(allItems)).toHaveAttribute("data-collection-count", "2");
  await control(page, "button", "sidebar-topics-toggle").click();
  const making = topic(page, "Making things");
  await expect(countOf(making)).toHaveAttribute("data-collection-count", "1");
  await expect(topic(page, "Everyday discoveries")).toHaveCount(0);
  await testInfo.attach("library-filter", {
    body: await page.screenshot(),
    contentType: "image/png",
  });

  await making.click();
  await expect(listRows(page)).toHaveCount(1);
  await expect(articleButton(page, workshop)).toBeVisible();
  await allItems.click();
  await expect(listRows(page)).toHaveCount(2);

  // The chosen tag is removed from the keyboard.
  await library.focus();
  await library.press("Backspace");
  // Under All, All items shows the library's article count, not the match count.
  await expect(countOf(allItems)).not.toHaveAttribute(
    "data-collection-count",
    "2"
  );
  // Collections show their article counts under All.
  await expect(countOf(making)).toHaveCount(1);
  await expect(listRows(page)).not.toHaveCount(2);
});

test("removing the tag from an article keeps it in the open list", async ({
  page,
}) => {
  await startCapture(page);
  await openFilterPanel(page);
  await chooseLibraryTag(page, "proj", "Projects");
  const allItems = control(page, "button", "all-items");
  await allItems.click();
  await expect(listRows(page)).toHaveCount(2);

  await articleButton(page, workshop).click();
  await control(page, "tab", "inspector-tags").click();
  // The chosen tag is also a chip in the filter panel.
  const projects = page.getByTestId("annotation-tags").getByRole("button", {
    name: "Projects",
    exact: true,
    pressed: true,
  });
  await projects.click();
  await expect(projects).toHaveCount(0);

  // The number follows the change, and the list stays as the user found it.
  await expect(countOf(allItems)).toHaveAttribute("data-collection-count", "1");
  await expect(listRows(page)).toHaveCount(2);
  await expect(articleButton(page, workshop)).toBeVisible();

  // Another choice lists the matches afresh.
  await control(page, "radio", "filter-unread").click();
  await control(page, "radio", "filter-all").click();
  await expect(listRows(page)).toHaveCount(1);
});

test("words find the Collections that hold a known article", async ({
  page,
}) => {
  await startCapture(page);
  await openFilterPanel(page);
  await control(page, "combobox", "filter-library").fill("workshop");

  await control(page, "button", "sidebar-topics-toggle").click();
  await expect(countOf(topic(page, "Making things"))).toHaveAttribute(
    "data-collection-count",
    "1"
  );
  await expect(topic(page, "Everyday discoveries")).toHaveCount(0);
  await topic(page, "Making things").click();
  await expect(listRows(page).first()).toBeVisible();
  await expect(articleButton(page, workshop)).toBeVisible();
});

test("the words before a chosen tag stay as text, and Clear tags keeps them", async ({
  page,
}) => {
  await startCapture(page);
  await openFilterPanel(page);
  const library = await chooseLibraryTag(page, "garden proj", "Projects");
  await expect(library).toHaveValue("garden ");
  await expect(library).toBeFocused();

  const clear = control(page, "button", "clear-filter-tags");
  await clear.click();
  await expect(clear).toHaveCount(0);
  await expect(library).toHaveValue("garden ");
  await expect(library).toBeFocused();
});

test("the tag menu lists the tags that are not chosen yet", async ({
  page,
}) => {
  await startCapture(page);
  await openFilterPanel(page);
  const button = control(page, "button", "filter-tags");
  const items = page.getByRole("menuitem");
  await button.click();
  await expect(items).toHaveText(["Outdoors", "Projects"]);
  await items.filter({ hasText: "Projects" }).click();
  await expect(items).toHaveCount(0);
  await button.click();
  await expect(items).toHaveText(["Outdoors"]);
});

test("the list footer stays at the bottom while the library is matched", async ({
  page,
}) => {
  await startCapture(page);
  await openFilterPanel(page);
  await page.evaluate(() => {
    const tops = new Set<number>();
    Object.assign(window, { footerTops: tops });
    const sample = () => {
      const footer = document.querySelector('[data-testid="list-footer"]');
      if (footer) tops.add(Math.round(footer.getBoundingClientRect().top));
      requestAnimationFrame(sample);
    };
    sample();
  });
  await control(page, "combobox", "filter-library").fill("workshop");
  await expect(listRows(page)).toHaveCount(1);
  expect(
    await page.evaluate(
      () => (window as unknown as { footerTops: Set<number> }).footerTops.size
    )
  ).toBe(1);
});
