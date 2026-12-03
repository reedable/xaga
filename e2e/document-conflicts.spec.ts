import {
  articleButton,
  control,
  expect,
  openArticle,
  reader,
  test,
  waitForCaptureReady,
} from "./fixtures";

const garden = "A garden for every season";
const externalParagraph = "A new paragraph from the external editor.";
const fixtureConflict = "Fixture annotation save was rejected.";

for (const reloadFails of [false, true]) {
  test(`rejected annotation save ${reloadFails ? "reports a reload failure" : "reloads the edited article"}`, async ({
    page,
  }) => {
    const scenario = reloadFails
      ? "annotation-conflict-reload-failure"
      : "annotation-conflict";
    await page.goto(`/?scenario=${scenario}`);
    await waitForCaptureReady(page);
    await openArticle(page, garden);
    const document = reader(page);
    await document.locator("article p").first().click({ clickCount: 3 });
    await control(page, "button", "blue").click();

    const alert = page.getByRole("alert");
    await expect(alert).toContainText(fixtureConflict);
    if (reloadFails) {
      await control(alert, "button", "dismiss-notification").click();
      await expect(alert).not.toBeEmpty();
      await expect(alert).not.toContainText(fixtureConflict);
      await expect(document.getByText(externalParagraph)).toHaveCount(0);
    } else {
      await expect(document.getByText(externalParagraph)).toBeVisible();
    }
    await expect(document.getByRole("heading", { level: 1 })).toHaveText(
      garden
    );
    await expect(document.locator("mark")).toHaveCount(0);
  });
}

test("a rejected Topic edit reloads the title and members in the open collection", async ({
  page,
}) => {
  await page.goto("/?scenario=topic-conflict");
  await waitForCaptureReady(page);
  await control(page, "button", "sidebar-topics-toggle").click();
  const topics = control(page, "list", "sidebar-topics-list");
  await topics
    .getByRole("button", { name: "Everyday discoveries", exact: true })
    .click();
  await control(page, "button", "filter-all").click();
  await expect(articleButton(page, garden)).toBeVisible();
  await control(page, "button", "edit-collection").click();
  const dialog = page.getByRole("dialog");
  await control(dialog, "textbox", "topic-title").fill("Rejected draft title");
  await control(dialog, "button", "save").click();

  await expect(page.getByRole("alert")).toContainText(
    "Fixture topic save was rejected."
  );
  await expect(dialog).toBeHidden();
  await expect(
    topics.getByRole("button", {
      name: "Observations from the external editor",
      exact: true,
    })
  ).toBeVisible();
  await expect(
    topics.getByRole("button", { name: "Rejected draft title", exact: true })
  ).toHaveCount(0);
  await expect(articleButton(page, "Following the water")).toBeVisible();
  await expect(articleButton(page, garden)).toHaveCount(0);
});
