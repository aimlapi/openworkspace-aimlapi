/*
 * The names of the functions in a desktop client. They would be a fifth of what everybody downloads, so a package has
 * none: `desktop-package.ts` keeps them in a file of their own beside it, and a client that ends unexpectedly writes
 * where in the program it was (apps/desktop/computer/src/reports.rs).
 *
 *   node scripts/desktop-names.ts <report> <open-workspace-….names.gz>   prints the report with the names in it
 */
import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";

/** What a report calls the client itself, among the system's libraries. */
const PROGRAM = "open-workspace";
export type Name = [at: number, name: string];

/** From what `nm -n` says of a program for macOS or Linux. */
export function ofSymbols(text: string): Name[] {
  const names: Name[] = [];
  let start = 0;
  for (const [, at, kind, name] of text.matchAll(/^([0-9a-f]+) (\w) (.+)$/gm)) {
    if (name === "__mh_execute_header") start = Number.parseInt(at, 16);
    else if (/[tT]/.test(kind)) names.push([Number.parseInt(at, 16) - start, name]);
  }
  return names;
}

/** From the map Microsoft's linker writes. */
export function ofMap(text: string): Name[] {
  const start = Number.parseInt(/Preferred load address is ([0-9a-f]+)/i.exec(text)?.[1] ?? "0", 16);
  // A function has an f behind its address. What stands without one is data.
  const functions = text.matchAll(/^ [0-9a-f]{4}:[0-9a-f]{8} +(\S+) +([0-9a-f]{16}) f/gm);
  return [...functions].map(([, name, at]): Name => [Number.parseInt(at, 16) - start, name]).sort(([a], [b]) => a - b);
}

export const keep = (names: Name[], file: string) => writeFileSync(file, gzipSync(names.map(([at, name]) => `${at.toString(16)} ${name}\n`).join(""), { level: 9 }));
export const kept = (file: string): Name[] => gunzipSync(readFileSync(file)).toString().trim().split("\n").map((line) => {
  const [at, name] = line.split(" ", 2);
  return [Number.parseInt(at, 16), name];
});

/** The report, with a name behind every place in the client. `read` makes names readable, all at once. */
export function named(report: string, names: Name[], read = readable) {
  const place = new RegExp(`^( *\\d+: ${PROGRAM}\\+0x)([0-9a-f]+)$`, "gm");
  const found = [...report.matchAll(place)].map(([, , at]) => {
    // What is written is where the call returns to, which can be the next function's beginning.
    const before = Number.parseInt(at, 16) - 1;
    let low = 0, high = names.length;
    while (low < high) { const middle = (low + high) >> 1; if (names[middle][0] <= before) low = middle + 1; else high = middle; }
    return names[low - 1]?.[1] ?? "?";
  });
  const words = read(found);
  let next = 0;
  return report.replace(place, (line) => `${line} ${words[next++]}`);
}

/** Rust's and C++'s own names as they are written in the source, where the system has the tool for it. */
function readable(names: string[]) {
  const mac = process.platform === "darwin";
  const { status, stdout } = spawnSync("c++filt", mac ? ["-_"] : [], { input: names.join("\n"), encoding: "utf8" });
  const read = status === 0 ? stdout.trimEnd().split("\n") : names;
  return read.length === names.length ? read : names;
}

if (process.argv[1] === import.meta.filename) {
  const [report, file] = process.argv.slice(2);
  if (!report || !file) throw new Error("Name the report and the file with the names of that very package.");
  console.log(named(readFileSync(report, "utf8"), kept(file)));
}
