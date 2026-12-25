import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { interfaceLanguages } from "@open-workspace/core/localization";
import { installed } from "./modules.ts";

/** Every widget the modules declare for the Workbench desk (decision 0141), as this copy has them. */
const declared = installed.flatMap(({ manifest }) => (manifest.widgets ?? []).map(widget => ({ ...widget, module: manifest.id })));
const client = (module: string, file: string) => join(import.meta.dirname, "../../../modules", module, "client", file);

test("the modules declare widgets, each drawn by the client of the module that declares it", () => {
  assert.deepEqual(declared.map(({ id }) => id).filter(id => id === "calendar.agenda" || id === "workbench.rhythm").sort(), ["calendar.agenda", "workbench.rhythm"]);
  for (const { id, module } of declared) assert.match(readFileSync(client(module, "manifest.tsx"), "utf8"), new RegExp(`"${id.replace(".", "\\.")}": \\{ View: lazy\\(`), id);
});

test("every widget has its name and description in every language people can choose", async () => {
  for (const { tag } of interfaceLanguages) {
    if (tag === "en-US") continue;
    for (const { id, module } of declared) {
      const catalog: Record<string, string> = (await import(client(module, tag === "zh-CN" ? "messages.zh-CN.ts" : `locales/${tag}.ts`))).default;
      const name = id.slice(id.indexOf(".") + 1);
      for (const field of ["label", "description"]) assert.ok(catalog[`${module}.widget.${name}.${field}`]?.trim(), `${tag} ${id} ${field}`);
    }
  }
});
