import DOMPurify, { type Config } from "dompurify";
import type { Element, Root, Text } from "hast";
import rehypeParse from "rehype-parse";
import rehypeRaw from "rehype-raw";
import rehypeStringify from "rehype-stringify";
import remarkGfm from "remark-gfm";
import remarkParse from "remark-parse";
import remarkRehype from "remark-rehype";
import { unified, type Plugin } from "unified";
import { hasRightToLeft, visibleText } from "./displayText";

// Renders links that lead nowhere as text: a missing or empty address, or a
// `#section` that this article does not contain. They become spans because the
// reader styles every `<a>` as a link.
function unlinkBrokenLinks() {
  return (tree: Root) => {
    const links: Element[] = [];
    const sections = new Set<string>();
    const visit = (parent: Root | Element) => {
      for (const node of parent.children) {
        if (node.type !== "element") continue;
        const { id, name } = node.properties;
        if (id) sections.add(String(id));
        if (node.tagName === "a") {
          if (name) sections.add(String(name));
          links.push(node);
        }
        visit(node);
      }
    };
    visit(tree);
    for (const link of links) {
      const { id, name, href } = link.properties;
      const address = String(href ?? "").trim();
      if (address.startsWith("#") ? hasSection(sections, address) : address)
        continue;
      // Other links may point here.
      const target = id ?? name;
      link.tagName = "span";
      link.properties = target ? { id: target } : {};
    }
  };
}

function hasSection(sections: Set<string>, href: string): boolean {
  const section = href.slice(1);
  if (sections.has(section)) return true;
  try {
    return sections.has(decodeURIComponent(section));
  } catch {
    return false;
  }
}

// Security-critical: The input comes from untrusted sources (feed content,
// .md files, etc) and the output is rendered in the app. rehype-raw lets
// embedded HTML through. The final DOMPurify pass is what stops script
// injection; it must stay, and it must stay last.
//
// The first pass is not the protection. It removes unsafe addresses, such as
// `javascript:`, so that unlinkBrokenLinks sees those links as broken. The
// final pass checks the HTML that step produces.
//
// Read docs/architecture/security/handling_persisted_content.md before
// making any changes.
async function render(
  markdown: string,
  rules: Config,
  finish: Plugin<[], Root>
): Promise<string> {
  const file = await unified()
    .use(remarkParse)
    .use(remarkGfm)
    .use(remarkRehype, { allowDangerousHtml: true })
    .use(rehypeRaw)
    .use(rehypeStringify)
    .process(markdown);
  const finished = await unified()
    .use(rehypeParse, { fragment: true })
    .use(finish)
    .use(unlinkBrokenLinks)
    .use(rehypeStringify)
    .process(DOMPurify.sanitize(String(file), rules));
  return DOMPurify.sanitize(String(finished), rules);
}

/** Renders an article's body, which comes from its website. */
export function markdownToHtml(markdown: string): Promise<string> {
  return render(markdown, {}, () => undefined);
}

// A summary is Feed data. It keeps its structure, links, and images, and none of
// what could restyle the reading pane, imitate its parts, or ask for input.
const SUMMARY_RULES: Config = {
  FORBID_TAGS: [
    "style",
    "form",
    "fieldset",
    "legend",
    "label",
    "input",
    "button",
    "select",
    "optgroup",
    "option",
    "datalist",
    "textarea",
    "output",
    "meter",
    "progress",
    "dialog",
    "bdo",
  ],
  FORBID_ATTR: ["style", "class", "popover"],
  ALLOW_DATA_ATTR: false,
};

// Removes hidden characters from the text of a summary, and IDs that the reading
// pane's own elements use.
function cleanSummary() {
  return (tree: Root) => {
    const texts: Text[] = [];
    const visit = (parent: Root | Element) => {
      for (const node of parent.children) {
        if (node.type === "text") texts.push(node);
        if (node.type !== "element") continue;
        const { properties } = node;
        for (const name of ["alt", "title"])
          if (typeof properties[name] === "string")
            properties[name] = visibleText(properties[name]);
        if (String(properties.id ?? "").startsWith("__xaga"))
          delete properties.id;
        visit(node);
      }
    };
    visit(tree);
    const rightToLeft = texts.some(({ value }) => hasRightToLeft(value));
    for (const text of texts) text.value = visibleText(text.value, rightToLeft);
  };
}

/** Renders an article's summary, which comes from its Feed. */
export function summaryToHtml(summary: string): Promise<string> {
  return render(summary, SUMMARY_RULES, cleanSummary);
}
