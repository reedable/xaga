import {
  articleButton,
  control,
  expect,
  selectFilter,
  sortTopic,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

test("the All Items list groups rows under one date heading that is not a focus stop", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "all");

  const list = page.getByTestId("entity-list-scroller");
  const heading = list.getByRole("heading", { level: 3 });
  await expect(heading).toHaveCount(1);
  await expect(heading).toHaveText("Thursday, January 15");
  await expect(heading).not.toHaveAttribute("tabindex", /.*/);

  const first = articleButton(page, "A garden for every season");
  await first.focus();
  await page.keyboard.press("ArrowDown");
  await expect(articleButton(page, "Following the water")).toBeFocused();
  await expect(articleButton(page, "Following the water")).toBeVisible();
});

test("a Topic groups by date only while sorted by most recent", async ({
  page,
}) => {
  await startCapture(page, "light", "topic-matches");
  await selectFilter(page, "all");
  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "list", "sidebar-topics-list")
    .getByRole("button", { name: "Everyday discoveries", exact: true })
    .click();

  const list = page.getByTestId("entity-list-scroller");
  await expect(list.getByRole("button")).not.toHaveCount(0);
  await expect(list.getByRole("heading", { level: 3 })).toHaveCount(0);
  await sortTopic(page, "timestamp");
  await expect(list.getByRole("heading", { level: 3 })).toHaveCount(1);
  await sortTopic(page, "similarity");
  await expect(list.getByRole("heading", { level: 3 })).toHaveCount(0);
  await expect(list.getByRole("button")).not.toHaveCount(0);
});

test("a History Collection groups articles by visit day and follows midnight", async ({
  page,
}) => {
  await page.clock.install({ time: new Date("2026-12-24T23:50:00Z") });
  const settings = await page.context().newPage();
  await settings.goto("/?window=settings");
  await waitForCaptureReady(settings);
  await control(settings, "switch", "reading-history").check();
  await settings.evaluate(
    (visits) =>
      localStorage.setItem("capture-history-visits", JSON.stringify(visits)),
    [
      { entryId: "garden", visitedAt: "2026-12-24T09:00:00.000Z" },
      { entryId: "water", visitedAt: "2026-12-23T23:59:00.000Z" },
      { entryId: "wood", visitedAt: "2026-12-22T08:00:00.000Z" },
    ]
  );
  await settings.close();
  await startCapture(page);
  await selectFilter(page, "all");
  await control(page, "button", "sidebar-history-toggle").click();
  await control(page, "button", "history:lastSevenDays").click();

  const headings = page
    .getByTestId("entity-list-scroller")
    .getByRole("heading", { level: 3 });
  await expect(headings).toHaveText([
    "Today",
    "Yesterday",
    "Tuesday, December 22",
  ]);
  // The rows keep the article's own date.
  await expect(articleButton(page, "A garden for every season")).toContainText(
    "Jan 15"
  );
  await articleButton(page, "A garden for every season").focus();
  await page.keyboard.press("ArrowDown");
  await expect(articleButton(page, "Following the water")).toBeFocused();

  await page.clock.fastForward("11:00");
  await expect(headings).toHaveText([
    "Yesterday",
    "Wednesday, December 23",
    "Tuesday, December 22",
  ]);
});
