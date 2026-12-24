import type { Element } from "stylis";

const KEYWORDS: Record<string, string> = { normal: "400", bold: "700" };

/**
 * Stylis plugin for Emotion. It repeats each `font-weight` as `--font-weight`,
 * which icons set their line from. `postcss.config.js` does the same for the
 * app's stylesheets.
 */
export function fontWeightPlugin(element: Element): void {
  if (element.type !== "decl" || element.props !== "font-weight") return;
  const weight = element.children as string;
  element.value += `--font-weight:${KEYWORDS[weight] ?? weight};`;
}
