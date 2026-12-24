import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { test } from "node:test";
import { blocks, type Block, type Mention } from "./text.ts";

/*
 * Messages of every form with the blocks they are read into. The desktop client reads messages in Rust, and its own
 * test (apps/desktop/apps/chat/src/text.rs) holds it to this same file, so that a message is the same in both.
 * After a change of the format, or for a new case, this writes what the parser makes of the texts into the file:
 * `node --experimental-strip-types modules/chat/contracts/text-cases.test.ts --write`. The client is changed with it.
 */
interface Case { name: string; text: string; mentions?: Mention[]; everyone?: boolean; blocks?: Block[] }

const file = new URL("./text-cases.json", import.meta.url);
const cases = JSON.parse(readFileSync(file, "utf8")) as Case[];
const read = (one: Case) => JSON.parse(JSON.stringify(blocks(one.text, one.mentions, one.everyone))) as Block[];

if (process.argv.includes("--write")) {
  // A case is a line, so that a change shows which of them are read differently.
  writeFileSync(file, `[\n${cases.map((one) => JSON.stringify({ ...one, blocks: read(one) })).join(",\n")}\n]\n`);
} else {
  for (const one of cases) {
    test(`a message is read as the desktop client expects it: ${one.name}`, () => assert.deepEqual(read(one), one.blocks));
  }
}
