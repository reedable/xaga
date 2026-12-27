import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

const root = fileURLToPath(new URL("../", import.meta.url));
const oxlint = path.join(root, "node_modules/.bin/oxlint");

function lint(source, relativePath = "fixture.tsx") {
  const directory = mkdtempSync(path.join(tmpdir(), "xaga-lint-"));
  try {
    const fixture = path.join(directory, relativePath);
    mkdirSync(path.dirname(fixture), { recursive: true });
    writeFileSync(fixture, source);
    const result = spawnSync(
      oxlint,
      [
        "--config",
        path.join(root, ".oxlintrc.json"),
        "--format",
        "json",
        fixture,
      ],
      { cwd: root, encoding: "utf8" }
    );
    assert.ifError(result.error);
    assert.ok(result.status === 0 || result.status === 1, result.stderr);
    return JSON.parse(result.stdout).diagnostics;
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}

for (const [name, jsx, message] of [
  ["title on the button", '<IconButton title="Back" />', null],
  [
    "title on a round toolbar button",
    '<ToolbarCircleButton title="Edit" />',
    null,
  ],
  [
    "disabled button wrapper",
    '<span title="Refresh"><IconButton disabled /></span>',
    null,
  ],
  ["missing title", "<IconButton />", /IconButton must have a title/],
  [
    "round toolbar button without title",
    "<ToolbarCircleButton />",
    /must have a title/,
  ],
  [
    "unrelated wrapper",
    '<div title="Back"><IconButton /></div>',
    /must have a title/,
  ],
  ["span without title", "<span><IconButton /></span>", /must have a title/],
  [
    "title too far above",
    '<span title="Back"><div><IconButton /></div></span>',
    /must have a title/,
  ],
  [
    "MUI Tooltip",
    '<Tooltip title="Back"><IconButton title="Back" /></Tooltip>',
    /native title attribute instead of a MUI Tooltip/,
  ],
]) {
  test(`tooltip rule: ${name}`, () => {
    const diagnostics = lint(
      `export default function Example() { return ${jsx}; }`
    );
    assert.equal(
      diagnostics.length,
      message ? 1 : 0,
      JSON.stringify(diagnostics)
    );
    if (message) assert.match(diagnostics[0].message, message);
  });
}

test("React Hooks rules still reject conditional hooks", () => {
  const diagnostics = lint(`
    import { useState } from "react";
    export default function Example({ enabled }: { enabled: boolean }) {
      if (enabled) useState(0);
      return null;
    }
  `);
  assert.ok(
    diagnostics.some((diagnostic) => /rules-of-hooks/.test(diagnostic.code)),
    JSON.stringify(diagnostics)
  );
});

test("TypeScript syntax rules still reject explicit any", () => {
  const diagnostics = lint("export type Example = any;");
  assert.ok(
    diagnostics.some((diagnostic) => /no-explicit-any/.test(diagnostic.code)),
    JSON.stringify(diagnostics)
  );
});

test("React Compiler checks still reject mutating props", () => {
  const diagnostics = lint(`
    export default function Example({ value }: { value: { count: number } }) {
      value.count = 1;
      return <div>{value.count}</div>;
    }
  `);
  assert.ok(
    diagnostics.some((diagnostic) => /immutability/.test(diagnostic.code)),
    JSON.stringify(diagnostics)
  );
});

test("module parsing rejects legacy octal literals", () => {
  const diagnostics = lint("export const example = 0123;");
  assert.ok(diagnostics.length > 0);
});

for (const [name, filename, source, count] of [
  [
    "JavaScript bridge",
    "src/platform/bridge.js",
    'export * from "./native/payloads";',
    1,
  ],
  [
    "export before import",
    "src/platform/TauriPlatform.ts",
    'export { EntrySchema }; import { EntrySchema } from "./native/payloads";',
    1,
  ],
  [
    "directory import",
    "src/components/View.ts",
    'import type { Value } from "../platform/native"; export type Example = Value;',
    1,
  ],
  [
    "namespace reexport",
    "src/platform/TauriPlatform.ts",
    'export * as payloads from "./native/payloads";',
    1,
  ],
  [
    "default reexport",
    "src/platform/TauriPlatform.ts",
    'import { EntrySchema } from "./native/payloads"; export default EntrySchema;',
    1,
  ],
  [
    "adapter",
    "src/platform/TauriPlatform.ts",
    'import { EntrySchema } from "./native/payloads"; void EntrySchema;',
    0,
  ],
  [
    "adapter tests",
    "src/platform/TauriPlatform.test.ts",
    'import { EntrySchema } from "./native/payloads.ts"; void EntrySchema;',
    0,
  ],
  [
    "internal tests",
    "src/platform/native/payloads.test.ts",
    'import { EntrySchema } from "./payloads"; void EntrySchema;',
    0,
  ],
  [
    "domain contract",
    "src/components/View.ts",
    'import type { Entry } from "../types"; export type Value = Entry;',
    0,
  ],
  [
    "article processor page",
    "src/articleProcessor.ts",
    'import { processorCaptureSchema } from "./platform/native/generated/schemas"; void processorCaptureSchema;',
    0,
  ],
  [
    "UI import",
    "src/components/View.ts",
    'import { EntrySchema } from "../platform/native/payloads"; void EntrySchema;',
    1,
  ],
  [
    "UI test",
    "src/components/View.test.ts",
    'import { EntrySchema } from "../platform/native/payloads"; void EntrySchema;',
    1,
  ],
  [
    "type only",
    "src/components/View.ts",
    'import type { EntrySchema } from "../platform/native/payloads"; export type Value = typeof EntrySchema;',
    1,
  ],
  [
    "dynamic",
    "src/components/View.ts",
    'void import("../platform/native/payloads");',
    1,
  ],
  [
    "dynamic template",
    "src/components/View.ts",
    "void import(`../platform/native/payloads`);",
    1,
  ],
  [
    "traversal",
    "src/components/View.ts",
    'void import("../platform/native/../native/payloads.ts");',
    1,
  ],
  [
    "named reexport",
    "src/platform/TauriPlatform.ts",
    'export { EntrySchema } from "./native/payloads";',
    1,
  ],
  [
    "star reexport",
    "src/platform/bridge.ts",
    'export * from "./native/payloads";',
    1,
  ],
  [
    "import then reexport",
    "src/platform/TauriPlatform.ts",
    'import { EntrySchema } from "./native/payloads"; export { EntrySchema };',
    1,
  ],
]) {
  test(`native adapter boundary: ${name}`, () => {
    const diagnostics = lint(source, filename).filter((d) =>
      /native-adapter-boundary/.test(d.code)
    );
    assert.equal(diagnostics.length, count, JSON.stringify(diagnostics));
  });
}

for (const [name, source, path, expected] of [
  [
    "Button from MUI",
    'import { Button } from "@mui/material";\nexport const a = Button;',
    "src/components/Example.tsx",
    1,
  ],
  [
    "IconButton among other MUI imports",
    'import { Dialog, IconButton } from "@mui/material";\nexport const a = [Dialog, IconButton];',
    "src/components/Example.tsx",
    1,
  ],
  [
    "ButtonBase from a MUI path",
    'import ButtonBase from "@mui/material/ButtonBase";\nexport const a = ButtonBase;',
    "src/components/Example.tsx",
    1,
  ],
  [
    "Button from the shared module",
    'import { Button } from "./controls/Button";\nexport const a = Button;',
    "src/components/Example.tsx",
    0,
  ],
  [
    "other MUI components",
    'import { Dialog } from "@mui/material";\nexport const a = Dialog;',
    "src/components/Example.tsx",
    0,
  ],
  [
    "the shared module itself",
    'import { Button as MuiButton } from "@mui/material";\nexport const a = MuiButton;',
    "src/components/controls/Button.tsx",
    0,
  ],
]) {
  test(`shared button rule: ${name}`, () => {
    const diagnostics = lint(source, path).filter((d) =>
      /shared-button-controls/.test(d.code)
    );
    assert.equal(diagnostics.length, expected, JSON.stringify(diagnostics));
  });
}
