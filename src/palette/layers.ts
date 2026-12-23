/** The palette layers that a user can turn off. */
export interface PaletteLayers {
  /** Xaga's accessibility changes to the macOS colors (`xaga.css`). */
  xaga: boolean;
}

/** The `data-palette` value that enables these layers in `index.css`. */
export function paletteAttribute({ xaga }: PaletteLayers): string {
  return xaga ? "macos xaga" : "macos";
}
