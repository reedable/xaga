import {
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
const shortcuts = (page: Page) =>
  control(page, "list", "sidebar-shortcuts-list");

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

async function pinTag(page: Page, name: string) {
  await control(page, "list", "sidebar-tags-list")
    .getByRole("button", { name: `Actions for ${name}` })
    .click();
  await page.getByTestId("tag-shortcut").click();
  await control(
    page.getByRole("dialog"),
    "combobox",
    "shortcut-location"
  ).selectOption("root");
  await control(page.getByRole("dialog"), "button", "save-shortcut").click();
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

test("a tag pinned from its actions menu opens Tags browsing with that tag", async ({
  page,
}) => {
  await start(page);
  await pinTag(page, "Outdoors");
  await control(page, "button", "sidebar-shortcuts-toggle").click();
  const shortcut = shortcuts(page).getByRole("button", {
    name: "Outdoors",
    exact: true,
  });
  await expect(shortcut).toBeVisible();
  // A tag shortcut shows no unread count.
  await expect(shortcut.locator("..")).not.toContainText(/\d/);
  await shortcut.click();
  await expect(shortcut).toHaveAttribute("aria-current", "true");
  await control(page, "button", "sidebar-tags-toggle").click();
  await expect(tagRow(page, "Outdoors")).toHaveAttribute(
    "aria-current",
    "true"
  );
  // Choosing No shortcut removes the pin and leaves the open list alone.
  await control(page, "list", "sidebar-tags-list")
    .getByRole("button", { name: "Actions for Outdoors" })
    .click();
  await page.getByTestId("tag-shortcut").click();
  const destination = control(
    page.getByRole("dialog"),
    "combobox",
    "shortcut-location"
  );
  await expect(destination).toHaveValue("root");
  await destination.selectOption("none");
  await control(page.getByRole("dialog"), "button", "save-shortcut").click();
  await expect(shortcut).toHaveCount(0);
  await expect(tagRow(page, "Outdoors")).toHaveAttribute(
    "aria-current",
    "true"
  );
});

test("deleting a pinned tag warns first and leaves a removable unavailable shortcut", async ({
  page,
}) => {
  await start(page);
  await pinTag(page, "Outdoors");
  await control(page, "list", "sidebar-tags-list")
    .getByRole("button", { name: "Actions for Outdoors" })
    .click();
  await page.getByTestId("delete-tag").click();
  const confirmation = page.getByRole("dialog");
  await expect(confirmation.getByTestId("pinned-warning")).toContainText(
    "pinned to Shortcuts"
  );
  await control(confirmation, "button", "delete").click();
  await expect(tagRow(page, "Outdoors")).toHaveCount(0);
  await control(page, "button", "sidebar-shortcuts-toggle").click();
  const unavailable = page.getByTestId("unavailable-shortcut");
  await expect(unavailable).toBeVisible();
  await unavailable.click();
  const details = page.getByRole("dialog");
  await expect(details).toContainText("We can’t find this tag.");
  await expect(control(details, "button", "retry")).toBeEnabled();
  await control(details, "button", "remove-shortcut").click();
  await expect(unavailable).toHaveCount(0);
});

test("deleting an unpinned tag shows no pinned warning", async ({ page }) => {
  await start(page);
  await control(page, "list", "sidebar-tags-list")
    .getByRole("button", { name: "Actions for Projects" })
    .click();
  await page.getByTestId("delete-tag").click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await expect(page.getByTestId("pinned-warning")).toHaveCount(0);
});

test("a read-only library does not offer tag shortcut changes", async ({
  page,
}) => {
  await start(page, "read-only");
  await control(page, "list", "sidebar-tags-list")
    .getByRole("button", { name: "Actions for Outdoors" })
    .click();
  await expect(page.getByTestId("tag-shortcut")).toHaveAttribute(
    "aria-disabled",
    "true"
  );
});

test("the unread collection filter keeps a pinned tag while its list has unread articles", async ({
  page,
}) => {
  await start(page);
  await pinTag(page, "Outdoors");
  await control(page, "button", "sidebar-shortcuts-toggle").click();
  const shortcut = shortcuts(page).getByRole("button", {
    name: "Outdoors",
    exact: true,
  });
  await control(page, "button", "sidebar-sort-trigger").click();
  await control(page, "checkbox", "filter-collections-unread").check();
  await page.keyboard.press("Escape");
  await expect(shortcut).toBeVisible();

  // Opening the only tagged article reads it, so the tag has nothing unread.
  await shortcut.click();
  await openArticle(page, "A garden for every season");
  await expect(shortcut).toHaveCount(0);
  await shareAction(page, "toggle-read");
  await expect(shortcut).toBeVisible();
});
