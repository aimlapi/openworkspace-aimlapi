import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { brotliDecompressSync, gunzipSync } from "node:zlib";
import { compress } from "./compress.mjs";

test("a page's text files get smaller copies with their content and their time, and nothing else does", async (context) => {
  const page = mkdtempSync(join(tmpdir(), "workspace-compress-"));
  context.after(() => rmSync(page, { recursive: true, force: true }));
  mkdirSync(join(page, "assets"));
  const text = "export const words = 'one two three';\n".repeat(200);
  writeFileSync(join(page, "assets", "index-abc.js"), text);
  writeFileSync(join(page, "assets", "small-abc.js"), "export {};");
  writeFileSync(join(page, "assets", "photo-abc.png"), text);
  writeFileSync(join(page, "index.html"), text);

  const sum = await compress(page);
  assert.deepEqual([sum.files, sum.before], [1, text.length]);
  assert.ok(sum.after < text.length / 10);
  assert.deepEqual(readdirSync(join(page, "assets")).sort(), ["index-abc.js", "index-abc.js.br", "index-abc.js.gz", "photo-abc.png", "small-abc.js"]);
  assert.deepEqual(readdirSync(page).sort(), ["assets", "index.html"]);
  const file = join(page, "assets", "index-abc.js");
  assert.equal(brotliDecompressSync(readFileSync(`${file}.br`)).toString(), text);
  assert.equal(gunzipSync(readFileSync(`${file}.gz`)).toString(), text);
  assert.equal(Math.round(statSync(`${file}.br`).mtimeMs), Math.round(statSync(file).mtimeMs));
  // Once more changes nothing: the copies are not compressed themselves.
  assert.equal((await compress(page)).files, 1);
});
