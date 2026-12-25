import { control, expect, openArticle, reader, test } from "./fixtures";

const garden = "A garden for every season";

test.beforeEach(async ({ page }) => {
  await page.goto("/?scenario=section-links");
  await openArticle(page, garden);
});

for (const input of ["pointer", "keyboard"]) {
  test(`a section link scrolls within the article by ${input}`, async ({
    page,
  }) => {
    const link = reader(page).getByRole("link", { name: "Jump to the end" });
    const section = reader(page).getByRole("heading", { name: "The end" });
    await expect(section).not.toBeInViewport();
    const entries = await page.evaluate(() => history.length);

    if (input === "pointer") await link.click();
    else await link.press("Enter");

    await expect(section).toBeInViewport();
    await expect(section).toBeFocused();
    await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
      garden
    );
    expect(await page.evaluate(() => history.length)).toBe(entries);
  });
}

test("a full URL opens as an article", async ({ page }) => {
  await reader(page).getByRole("link", { name: "another article" }).click();
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    "Following the water"
  );
  await expect(control(page, "button", "share")).toBeEnabled();
});
