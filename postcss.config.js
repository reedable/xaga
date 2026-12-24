import autoprefixer from "autoprefixer";

const KEYWORDS = { normal: "400", bold: "700" };

/** Repeats each `font-weight` as `--font-weight`, because CSS cannot read a font
 *  weight. An icon sets its line from it. `fontWeightPlugin` does the same for
 *  MUI's styles. */
const mirrorFontWeight = {
  postcssPlugin: "mirror-font-weight",
  Once(root) {
    root.walkDecls("font-weight", (declaration) => {
      declaration.cloneAfter({
        prop: "--font-weight",
        value: KEYWORDS[declaration.value] ?? declaration.value,
      });
    });
    root.walkDecls("font", (declaration) => {
      if (declaration.value === "inherit")
        declaration.cloneAfter({ prop: "--font-weight" });
    });
  },
};

export default { plugins: [mirrorFontWeight, autoprefixer()] };
