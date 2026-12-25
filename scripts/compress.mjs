// Writes each file of the built page once more as Brotli and once as gzip. A server that hands out the page
// (WORKSPACE_WEB_ROOT) sends the smaller copy to whoever takes it, at no cost at the time of the request: opening a
// spreadsheet asks for about 5 MB then, instead of 22. The image is built with it. It takes a folder other than dist.
import { readdirSync } from "node:fs";
import { readFile, stat, utimes, writeFile } from "node:fs/promises";
import { availableParallelism } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { promisify } from "node:util";
import { brotliCompress, constants, gzip } from "node:zlib";

const TEXT = /\.(?:js|mjs|css|svg|json|webmanifest|wasm|txt|xml)$/;
/** A smaller file saves no packet. */
const LEAST = 1024;
/** The highest, 11, makes the page a tenth smaller still and takes eight times as long, at every build of an image. */
const QUALITY = 9;
const [asBrotli, asGzip] = [promisify(brotliCompress), promisify(gzip)];

/** Compresses the files below a folder that gain from it, and says how many bytes they had and have as Brotli. */
export async function compress(folder) {
  const files = readdirSync(folder, { recursive: true }).filter((name) => TEXT.test(name)).map((name) => join(folder, name));
  const sum = { files: 0, before: 0, after: 0 };
  async function work() {
    for (let file = files.pop(); file; file = files.pop()) {
      const whole = await readFile(file);
      if (whole.length < LEAST) continue;
      const [small, common] = await Promise.all([
        asBrotli(whole, { params: { [constants.BROTLI_PARAM_QUALITY]: QUALITY, [constants.BROTLI_PARAM_SIZE_HINT]: whole.length } }),
        asGzip(whole, { level: 9 }),
      ]);
      const { atime, mtime } = await stat(file);
      for (const [end, bytes] of [["br", small], ["gz", common]]) {
        if (bytes.length >= whole.length) continue;
        await writeFile(`${file}.${end}`, bytes);
        // A page asks whether a file has changed by its time, whichever copy it got.
        await utimes(`${file}.${end}`, atime, mtime);
      }
      sum.files += 1;
      sum.before += whole.length;
      sum.after += Math.min(small.length, whole.length);
    }
  }
  await Promise.all(Array.from({ length: Math.min(4, availableParallelism()) }, work));
  return sum;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { files, before, after } = await compress(process.argv[2] ?? "dist");
  if (!files) {
    console.error("There is no built page to compress. Run the build first.");
    process.exit(1);
  }
  const size = (bytes) => `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  console.log(`Compressed ${files} files of the page: ${size(before)}, ${size(after)} as Brotli.`);
}
