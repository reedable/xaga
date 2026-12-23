import type { Page } from "@playwright/test";
import {
  control,
  expect,
  openArticle,
  test,
  waitForCaptureReady,
} from "./fixtures";

/** Declarations still in px, ignoring the parts of the rule that stay in px. */
function pixelDeclarations(page: Page) {
  return page.evaluate(() => {
    const found = new Set<string>();
    const visit = (rules: CSSRuleList) => {
      for (const rule of rules) {
        if (rule instanceof CSSStyleRule) {
          // The title bar clears the macOS window controls, which do not scale.
          if (!/TrafficLightSpacer|TitleBar/.test(rule.selectorText))
            for (const property of rule.style) {
              // The title bar's own sizes, and where the window controls sit, are px.
              if (
                /^((-webkit-)?(border|outline|box-shadow)|--titlebar-|--traffic-light-|--border|--.*(outline|shadow|radius))/i.test(
                  property
                )
              )
                continue;
              const value = rule.style.getPropertyValue(property);
              const pixels = value.match(/\d*\.?\d+px\b/g) ?? [];
              if (pixels.some((length) => parseFloat(length) > 1))
                found.add(`${rule.selectorText} { ${property}: ${value} }`);
            }
        }
        if ("cssRules" in rule) visit((rule as CSSGroupingRule).cssRules);
      }
    };
    for (const sheet of document.styleSheets) visit(sheet.cssRules);
    return [...found];
  });
}

async function sizes(page: Page) {
  const height = async (id: string) =>
    (await page.getByTestId(id).first().boundingBox())!.height;
  return {
    refresh: await height("sidebar-filter-trigger"),
    add: await height("sidebar-add"),
    filter: await height("filter-library"),
  };
}

test("the interface grows with the root font size", async ({ page }) => {
  await page.goto("/");
  await waitForCaptureReady(page);
  await page.getByTestId("sidebar-filter-trigger").click();
  const before = await sizes(page);
  await page.addStyleTag({ content: "html { font-size: 24px; }" });
  const after = await sizes(page);
  const toolbar = await page
    .getByTestId("sidebar-filter-trigger")
    .boundingBox();
  expect(toolbar!.y).toBeGreaterThanOrEqual(0);
  for (const key of ["refresh", "add", "filter"] as const)
    expect(after[key] / before[key], key).toBeCloseTo(1.5, 1);
});

test("menus, dialogs, and settings are styled in rem", async ({ page }) => {
  await page.goto("/");
  await waitForCaptureReady(page);
  await page.getByTestId("sidebar-filter-trigger").click();
  await page.getByTestId("sidebar-topics-toggle").click();
  await control(page, "list", "sidebar-topics-list")
    .getByRole("button")
    .first()
    .click({ button: "right" });
  await page.getByTestId("edit-row-collection").click();
  await expect(page.getByRole("dialog")).toBeVisible();
  expect(await pixelDeclarations(page)).toEqual([]);

  await page.goto("/");
  await waitForCaptureReady(page);
  await openArticle(page, "Following the water");
  expect(await pixelDeclarations(page)).toEqual([]);

  await page.goto("/?window=error-console");
  await expect(page.locator("#root > *").first()).toBeVisible();
  expect(await pixelDeclarations(page)).toEqual([]);

  await page.goto("/?window=settings");
  await expect(control(page, "button", "switch-library")).toBeVisible();
  for (const section of ["general", "appearance", "security", "privacy"]) {
    await control(page, "button", `settings-${section}`).click();
    expect(await pixelDeclarations(page), section).toEqual([]);
  }
});
