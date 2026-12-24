// Copies the icons the desktop client draws from Google Material Symbols into apps/desktop/ui/icons, by the names in
// names.txt there and in each app's apps/desktop/apps/<name>/icons.txt. The page's icons are scripts/icons.mjs. Run
// `node scripts/desktop-icons.mjs` after changing a list, or after the page's own artwork changed: the marks of the apps
// (`app-…`) and of uploaded files (`file-…`) are cut out of the page's sprites, so that both clients show the same.
import { copyFileSync, existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const folder = fileURLToPath(new URL("../apps/desktop/ui/icons", import.meta.url));
const symbols = join(dirname(createRequire(import.meta.url).resolve("@material-symbols/svg-400/package.json")), "outlined");
const apps = fileURLToPath(new URL("../apps/desktop/apps", import.meta.url));
const lists = [join(folder, "names.txt"), ...readdirSync(apps).map((app) => join(apps, app, "icons.txt")).filter(existsSync)];
const read = (list) => readFileSync(list, "utf8").split("\n").map((line) => line.replace(/#.*/, "").trim()).filter(Boolean);
const names = [...new Set(lists.flatMap(read))];
const missing = names.filter((name) => !existsSync(join(symbols, `${name}.svg`)));
if (missing.length) { console.error(`Material Symbols has no ${missing.join(", ")}.`); process.exit(1); }
const root = fileURLToPath(new URL("..", import.meta.url));
const text = (path) => readFileSync(join(root, path), "utf8");
const sprites = ["interfaces/google/product-marks.svg", "platform/client-core/src/attachment-marks.svg",
  ...["forms", "office", "projects", "sites"].map((module) => `modules/${module}/client/product-mark${module === "office" ? "s" : ""}.svg`)];
// The client draws an app's mark in one color of its choice. What is white in it is therefore cut out.
const inked = (drawing) => drawing.replace(/<g fill="currentColor">(.*?)<\/g>\s*<g fill="white">(.*?)<\/g>/s, (_, ink, white) =>
  `<mask id="cut"><path fill="white" d="M0 0h24v24H0z"/><g fill="black">${white.replaceAll('stroke="white"', 'stroke="black"')}</g></mask><g mask="url(#cut)">${ink}</g>`);
const marks = new Map(sprites.flatMap((sprite) => [...text(sprite).matchAll(/<symbol id="((?:app|file)-[^"]+)" viewBox="([^"]+)">(.*?)<\/symbol>/gs)]
  .map(([, name, box, drawing]) => [name, `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}">${name.startsWith("app-") ? inked(drawing) : drawing}</svg>\n`])));
// The star of the agents, in its own colors and as a shape alone.
const star = text("platform/client-core/src/agent-entry.svg");
marks.set("app-agent-color", star);
marks.set("app-agent", `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${star.match(/viewBox="([^"]+)"/)[1]}"><path d="${star.match(/<path d="([^"]+)"/)[1]}"/></svg>\n`);
const smartDoc = text("modules/office/client/glyphs.ts").match(/name: "SmartDoc",.*?f24: "([^"]+)"/s)[1];
marks.set("app-smartdoc", `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -960 960 960"><path d="${smartDoc}"/></svg>\n`);
for (const file of readdirSync(folder)) {
  const name = file.slice(0, -4);
  if (file.endsWith(".svg") && !names.includes(name) && !marks.has(name)) rmSync(join(folder, file));
}
for (const name of names) copyFileSync(join(symbols, `${name}.svg`), join(folder, `${name}.svg`));
for (const [name, mark] of marks) writeFileSync(join(folder, `${name}.svg`), mark);
console.log(`${names.length} icons, ${marks.size} marks of the page`);
