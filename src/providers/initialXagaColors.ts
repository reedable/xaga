/** The saved setting from the native bootstrap script, or the default. */
export function initialXagaColors(): boolean {
  const value = (window as Window & { __XAGA_COLORS__?: unknown })
    .__XAGA_COLORS__;
  return typeof value === "boolean" ? value : true;
}
