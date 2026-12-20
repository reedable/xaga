import type { Element } from "stylis";

/** The root font size at which the interface is designed. */
const ROOT_SIZE = 16;

// Lines, corners, and shadows stay in px, including the custom properties that
// carry them. MUI's other custom properties hold sizes and are converted.
const KEPT_PROPERTIES =
  /^((-webkit-)?(border|outline|box-shadow)|--.*(border|outline|shadow|radius))/i;

export function toRem(value: string): string {
  return value.replace(
    // Quoted strings and URLs match first, so their contents are left alone.
    /("[^"]*"|'[^']*'|url\([^)]*\))|(\d*\.?\d+)px\b/g,
    (match, verbatim: string | undefined, pixels: string) =>
      verbatim || Number(pixels) <= 1
        ? match
        : `${Number(pixels) / ROOT_SIZE}rem`
  );
}

/**
 * Stylis plugin for Emotion. MUI writes its paddings and sizes in px; this
 * makes them follow the root font size, as the app's own styles do.
 */
export function remStylePlugin(element: Element): void {
  if (element.type !== "decl") return;
  const property = element.props as string;
  if (KEPT_PROPERTIES.test(property)) return;
  const value = element.children as string;
  const converted = toRem(value);
  if (converted === value) return;
  element.children = converted;
  element.value = `${property}:${converted};`;
  element.length = property.length;
}
