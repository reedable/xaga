const ICON_BUTTONS = new Set(["IconButton", "ToolbarCircleButton"]);

// Tooltips are the platform's native ones: a `title` attribute. A MUI Tooltip
// would draw a second, differently styled tooltip over the native one.
export default {
  meta: {
    type: "problem",
    messages: {
      missingTitle:
        "IconButton must have a title, or sit directly inside a span that has one.",
      muiTooltip:
        "Use the native title attribute instead of a MUI Tooltip, so there is one macOS tooltip.",
    },
  },
  create(context) {
    const hasTitle = (opening) =>
      opening?.attributes?.some(
        (attribute) =>
          attribute.type === "JSXAttribute" &&
          attribute.name?.type === "JSXIdentifier" &&
          attribute.name.name === "title"
      );

    const isSpanWithTitle = (element) =>
      element?.type === "JSXElement" &&
      element.openingElement?.name?.type === "JSXIdentifier" &&
      element.openingElement?.name?.name === "span" &&
      hasTitle(element.openingElement);

    return {
      JSXOpeningElement(node) {
        if (node.name.type !== "JSXIdentifier") return;

        if (node.name.name === "Tooltip") {
          context.report({ node, messageId: "muiTooltip" });
          return;
        }

        if (!ICON_BUTTONS.has(node.name.name)) return;
        if (hasTitle(node)) return;
        // A disabled button swallows the pointer events its tooltip needs, so
        // the title goes on a span around it.
        if (isSpanWithTitle(node.parent.parent)) return;

        context.report({ node, messageId: "missingTitle" });
      },
    };
  },
};
