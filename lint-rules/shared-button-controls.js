const BANNED = new Set([
  "Button",
  "IconButton",
  "ToggleButton",
  "ToggleButtonGroup",
  "ButtonBase",
]);

// Every button comes from src/components/controls, so a fix to a button's look
// or behavior reaches all of them. Only that folder may import MUI's.
export default {
  meta: {
    type: "problem",
    messages: {
      direct:
        "Import {{name}} from src/components/controls, not from MUI, so every button shares one implementation.",
    },
  },
  create(context) {
    const file = (context.filename ?? context.getFilename()).replaceAll(
      "\\",
      "/"
    );
    if (file.includes("/src/components/controls/")) return {};
    return {
      ImportDeclaration(node) {
        const source = node.source.value;
        if (source !== "@mui/material" && !source.startsWith("@mui/material/"))
          return;
        for (const specifier of node.specifiers) {
          const name =
            specifier.type === "ImportSpecifier"
              ? specifier.imported.name
              : specifier.type === "ImportDefaultSpecifier"
                ? source.split("/").pop()
                : null;
          if (name && BANNED.has(name))
            context.report({
              node: specifier,
              messageId: "direct",
              data: { name },
            });
        }
      },
    };
  },
};
