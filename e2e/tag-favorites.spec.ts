import {
  selectFilter,
  waitForCaptureReady,
  control,
  expect,
  openArticle,
  shareAction,
  test,
} from "./fixtures";
import type { Page } from "@playwright/test";

const tagRow = (page: Page, name: string) =>
  control(page, "list", "sidebar-tags-list")
    .getByTestId("tag-row")
    .filter({ hasText: name });
const favorites = (page: Page) =>
  control(page, "list", "sidebar-favorites-list");

async function start(page: Page, scenario?: string) {
  await page.goto(scenario ? `/?scenario=${scenario}` : "/");
  if (scenario?.startsWith("read-only"))
    await control(
      page.getByRole("dialog"),
      "button",
      "continue-read-only"
    ).click();
  await waitForCaptureReady(page);
  await control(page, "button", "sidebar-tags-toggle").click();
}

async function favoriteTag(page: Page, name: string) {
  await tagRow(page, name).click({ button: "right" });
  await page.getByTestId("tag-favorite").click();
  await control(
    page.getByRole("dialog"),
    "combobox",
    "favorite-location"
  ).selectOption("root");
  await control(page.getByRole("dialog"), "button", "save-favorite").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
}

test("the Tags list selects one tag at a time like the other collection lists", async ({
  page,
}) => {
  await start(page);
  const list = control(page, "list", "sidebar-tags-list");
  await expect(list.getByRole("checkbox")).toHaveCount(0);
  await tagRow(page, "Projects").click();
  await expect(tagRow(page, "Projects")).toHaveAttribute(
    "aria-current",
    "true"
  );
  await tagRow(page, "Outdoors").click();
  await expect(tagRow(page, "Outdoors")).toHaveAttribute(
    "aria-current",
    "true"
  );
  await expect(tagRow(page, "Projects")).not.toHaveAttribute(
    "aria-current",
    "true"
  );
  // Choosing the selected tag again keeps it selected.
  await tagRow(page, "Outdoors").click();
  await expect(tagRow(page, "Outdoors")).toHaveAttribute(
    "aria-current",
    "true"
  );
  await page.keyboard.press("Tab");
  await tagRow(page, "Projects").focus();
  await page.keyboard.press("Enter");
  await expect(tagRow(page, "Projects")).toHaveAttribute(
    "aria-current",
    "true"
  );
  await expect(tagRow(page, "Outdoors")).not.toHaveAttribute(
    "aria-current",
    "true"
  );
});

test("a tag favorited from its actions menu opens Tags browsing with that tag", async ({
  page,
}) => {
  await start(page);
  await favoriteTag(page, "Outdoors");
  await control(page, "button", "sidebar-favorites-toggle").click();
  const favorite = favorites(page).getByRole("button", {
    name: "Outdoors",
    exact: true,
  });
  await expect(favorite).toBeVisible();
  // Under All, a tag favorite shows how many articles carry the tag.
  await expect(
    favorite.locator("..").locator("[data-collection-count]")
  ).toHaveAttribute("data-collection-count", "1");
  await favorite.click();
  await expect(favorite).toHaveAttribute("aria-current", "true");
  await control(page, "button", "sidebar-tags-toggle").click();
  await expect(tagRow(page, "Outdoors")).not.toHaveAttribute("aria-current");
  // Choosing No Favorite removes the favorite and leaves the open list alone.
  await tagRow(page, "Outdoors").click({ button: "right" });
  await page.getByTestId("tag-favorite").click();
  const destination = control(
    page.getByRole("dialog"),
    "combobox",
    "favorite-location"
  );
  await expect(destination).toHaveValue("root");
  await destination.selectOption("none");
  await control(page.getByRole("dialog"), "button", "save-favorite").click();
  await expect(favorite).toHaveCount(0);
  await expect(tagRow(page, "Outdoors")).toHaveAttribute(
    "aria-current",
    "true"
  );
});

test("deleting a favorited tag warns first and leaves a removable unavailable favorite", async ({
  page,
}) => {
  await start(page);
  await favoriteTag(page, "Outdoors");
  await tagRow(page, "Outdoors").click({ button: "right" });
  await page.getByTestId("edit-tag").click();
  await page.getByTestId("delete-tag").click();
  const confirmation = page.getByRole("dialog");
  await expect(confirmation.getByTestId("favorited-warning")).toBeVisible();
  await control(confirmation, "button", "confirm-delete").click();
  await expect(tagRow(page, "Outdoors")).toHaveCount(0);
  await control(page, "button", "sidebar-favorites-toggle").click();
  const unavailable = page.getByTestId("unavailable-favorite");
  await expect(unavailable).toBeVisible();
  await unavailable.click();
  const details = page.getByRole("dialog");
  await expect(details).toContainText("We can’t find this tag.");
  await expect(control(details, "button", "retry")).toBeEnabled();
  await control(details, "button", "remove-favorite").click();
  await expect(unavailable).toHaveCount(0);
});

test("deleting an unpinned tag shows no favorited warning", async ({
  page,
}) => {
  await start(page);
  await tagRow(page, "Projects").click({ button: "right" });
  await page.getByTestId("edit-tag").click();
  await page.getByTestId("delete-tag").click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await expect(page.getByTestId("favorited-warning")).toHaveCount(0);
});

test("a read-only library does not offer tag favorite changes", async ({
  page,
}) => {
  await start(page, "read-only");
  await tagRow(page, "Outdoors").click({ button: "right" });
  await expect(page.getByTestId("tag-favorite")).toHaveAttribute(
    "aria-disabled",
    "true"
  );
});

test("the unread collection filter keeps a favorited tag in place until the filter changes", async ({
  page,
}) => {
  await start(page);
  await favoriteTag(page, "Outdoors");
  await control(page, "button", "sidebar-favorites-toggle").click();
  const favorite = favorites(page).getByRole("button", {
    name: "Outdoors",
    exact: true,
  });
  await selectFilter(page, "unread");
  await expect(favorite).toBeVisible();

  // Opening the only tagged article reads it, so the tag has nothing unread.
  await favorite.click();
  await openArticle(page, "A garden for every season");
  const count = favorite.locator("..").locator("[data-collection-count]");
  await expect(count).toHaveCount(0);
  await expect(favorite).toBeVisible();
  await selectFilter(page, "all");
  await selectFilter(page, "unread");
  await expect(favorite).toHaveCount(0);
  await selectFilter(page, "all");
  await shareAction(page, "toggle-read");
  await selectFilter(page, "unread");
  await expect(favorite).toBeVisible();
});

test("highlights a Tag only in the place it was opened from", async ({
  page,
}) => {
  await start(page);
  await favoriteTag(page, "Projects");
  await tagRow(page, "Projects").click();
  await expect(tagRow(page, "Projects")).toHaveAttribute(
    "aria-current",
    "true"
  );
  await control(page, "button", "sidebar-favorites-toggle").click();
  const favorite = favorites(page).getByRole("button", {
    name: "Projects",
    exact: true,
  });
  await expect(favorite).not.toHaveAttribute("aria-current");
  await favorite.click();
  await expect(favorite).toHaveAttribute("aria-current", "true");
  await control(page, "button", "sidebar-tags-toggle").click();
  await expect(tagRow(page, "Projects")).not.toHaveAttribute("aria-current");
});
