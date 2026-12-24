import type { Locator, Page, TestInfo } from "@playwright/test";
import {
  chooseLibraryTag,
  control,
  expect,
  openArticle,
  startCapture,
  test,
} from "./fixtures";

/** Press Tab until the control has focus, as a keyboard user reaches it. */
async function tabTo(page: Page, target: Locator) {
  await expect(async () => {
    await page.keyboard.press("Tab");
    await expect(target).toBeFocused({ timeout: 100 });
  }).toPass({ intervals: [0] });
}

async function expectRing(target: Locator) {
  await expect(target).toBeFocused();
  await expect(target).toHaveCSS("outline-style", "solid");
  await expect(target).toHaveCSS("outline-width", "3px");
  const ring = await target.evaluate((element) => {
    const probe = document.createElement("i");
    probe.style.color = "var(--focus-ring)";
    element.append(probe);
    const expected = getComputedStyle(probe).color;
    probe.remove();
    return { actual: getComputedStyle(element).outlineColor, expected };
  });
  expect(ring.actual).toBe(ring.expected);
}

async function attach(page: Page, testInfo: TestInfo, name: string) {
  await testInfo.attach(name, {
    body: await page.screenshot(),
    contentType: "image/png",
  });
}

for (const theme of ["light", "dark"] as const) {
  test(`a Sidebar section header shows keyboard focus in the ${theme} theme`, async ({
    page,
  }, testInfo) => {
    await startCapture(page, theme);
    const header = control(page, "button", "sidebar-topics-toggle");
    await expect(header).toHaveCSS("outline-style", "none");
    const box = await header.boundingBox();

    await tabTo(page, header);
    await expectRing(header);
    expect(await header.boundingBox()).toEqual(box);
    await attach(page, testInfo, `header-collapsed-${theme}`);

    await page.keyboard.press("Enter");
    await expect(header).toHaveAttribute("aria-pressed", "true");
    await expectRing(header);
    await attach(page, testInfo, `header-expanded-${theme}`);
  });

  test(`a chosen tag in the library filter shows keyboard focus in the ${theme} theme`, async ({
    page,
  }, testInfo) => {
    await startCapture(page, theme);
    await chooseLibraryTag(page, "proj", "Projects");
    const chip = page.getByRole("button", {
      name: "Projects",
      exact: true,
      pressed: true,
    });
    await expect(chip).toHaveCSS("outline-style", "none");
    const box = await chip.boundingBox();

    await tabTo(page, chip);
    await expectRing(chip);
    expect(await chip.boundingBox()).toEqual(box);
    await attach(page, testInfo, `filter-chip-${theme}`);

    // The headers count matches while the library is filtered.
    const header = control(page, "button", "sidebar-topics-toggle");
    await tabTo(page, header);
    await expectRing(header);
    await attach(page, testInfo, `header-filtered-${theme}`);
  });
}

test("an article's tags show keyboard focus whether or not they are assigned", async ({
  page,
}, testInfo) => {
  await startCapture(page);
  await openArticle(page, "Making room for a workshop");
  await control(page, "tab", "inspector-tags").click();
  const chips = page.getByTestId("annotation-tags").locator("[aria-pressed]");
  const assigned = chips.and(page.locator('[aria-pressed="true"]')).first();
  const unassigned = chips.and(page.locator('[aria-pressed="false"]')).first();
  for (const [name, chip] of Object.entries({ assigned, unassigned })) {
    await chip.focus();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Shift+Tab");
    await expectRing(chip);
    await attach(page, testInfo, `article-chip-${name}`);
  }
});

test("a click shows no focus ring", async ({ page }) => {
  await startCapture(page);
  const header = control(page, "button", "sidebar-topics-toggle");
  await header.click();
  await expect(header).toHaveAttribute("aria-pressed", "true");
  await expect(header).toHaveCSS("outline-style", "none");

  await openArticle(page, "Making room for a workshop");
  await control(page, "tab", "inspector-tags").click();
  const chip = page
    .getByTestId("annotation-tags")
    .getByRole("button", { name: "Outdoors", exact: true });
  const pressed = await chip.getAttribute("aria-pressed");
  await chip.click();
  await expect(chip).not.toHaveAttribute("aria-pressed", pressed!);
  await expect(chip).toHaveCSS("outline-style", "none");
});
