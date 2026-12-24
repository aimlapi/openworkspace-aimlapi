import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { keep, kept, named, ofMap, ofSymbols } from "./desktop-names.ts";

const symbols = `0000000100000000 T __mh_execute_header
0000000100001000 t _first
0000000100001080 T _second
0000000100001100 d _data
0000000100001200 t _third
`;
const map = ` ows_desktop

 Preferred load address is 0000000140000000

 Start         Length     Name                   Class
 0001:00000000 00a1b2c3H .text                   CODE

  Address         Publics by Value              Rva+Base               Lib:Object

 0001:00000000       first                      0000000140001000 f   one.obj
 0001:00000200       third                      0000000140001200 f i two.obj
 0002:00000000       data                       0000000140005000     two.obj
 0001:00000080       second                     0000000140001080 f   two.obj
`;

test("a name is found by its place in the program, whichever system it is for", () => {
  assert.deepEqual(ofSymbols(symbols), [[0x1000, "_first"], [0x1080, "_second"], [0x1200, "_third"]]);
  assert.deepEqual(ofMap(map), [[0x1000, "first"], [0x1080, "second"], [0x1200, "third"]]);
  // A program for Linux begins at nothing.
  assert.deepEqual(ofSymbols("0000000000001000 T first\n                 U taken\n"), [[0x1000, "first"]]);
});

test("a report gets the names of the client's own functions and keeps everything else", () => {
  const folder = mkdtempSync(join(tmpdir(), "ows-names-"));
  try {
    const file = join(folder, "names.gz");
    keep(ofMap(map), file);
    const report = "Open Workspace 1.0.0\nit failed at 12: open-workspace+0x1090\n\n  0: open-workspace+0x1080\n  1: open-workspace+0x1090\n  2: libsystem+0x1090\n  3: open-workspace+0x10\n";
    // The first returns to where the second function begins: it was the function before that called.
    assert.equal(named(report, kept(file), (names) => names), "Open Workspace 1.0.0\nit failed at 12: open-workspace+0x1090\n\n  0: open-workspace+0x1080 first\n  1: open-workspace+0x1090 second\n  2: libsystem+0x1090\n  3: open-workspace+0x10 ?\n");
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});
