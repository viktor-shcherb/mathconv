// Throughput of the npm package on the benchmark set.
//
// `cargo xtask throughput --node <package>` runs this script with the
// directory of the built package:
//
//     node bench/js/throughput.mjs <package> <runs> <formulas-directory>
//
// For each file of the benchmark set, each target and each of the calls
// `convert`, one formula per call, and `Converter.convertBatch`, the whole
// file in one call, it prints one line of JSON with the number of
// formulas and the time of one pass over the file in each run. The files
// of the directory hold MathML, and those of each subdirectory the source
// format it is named after, such as `latex/typical.txt`. Like the
// Rust driver, a run times the pass nine times, each time repeating it for
// at least 10 ms, and keeps the best; one pass before the runs warms up
// the converter.

import { readFileSync, readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [packageDirectory, runs, formulasDirectory] = process.argv.slice(2);
const mathconv = await import(pathToFileURL(join(resolve(packageDirectory), "node.js")).href);

const TARGETS = ["latex", "text", "mathml"];
// Timed repetitions per run, of which the best counts.
const REPETITIONS = 9;
// A repetition lasts at least this long, in milliseconds.
const REPETITION_TIME = 10;

/** The best time of one call of `convertFile` in one run, in seconds. */
function secondsPerPass(convertFile) {
  let best = Infinity;
  for (let repetition = 0; repetition < REPETITIONS; repetition += 1) {
    let passes = 0;
    const start = performance.now();
    let elapsed = 0;
    while (elapsed < REPETITION_TIME) {
      convertFile();
      passes += 1;
      elapsed = performance.now() - start;
    }
    best = Math.min(best, elapsed / passes / 1000);
  }
  return best;
}

/** The names of the `.txt` files of a directory, in name order. */
function textFiles(directory) {
  return readdirSync(directory)
    .filter((name) => name.endsWith(".txt"))
    .sort();
}

const files = textFiles(formulasDirectory).map((file) => ({ file, source: "mathml" }));
const folders = readdirSync(formulasDirectory, { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name)
  .sort();
for (const source of folders) {
  for (const name of textFiles(join(formulasDirectory, source))) {
    files.push({ file: `${source}/${name}`, source });
  }
}
for (const { file, source } of files) {
  const text = readFileSync(join(formulasDirectory, file), "utf8");
  const formulas = text.split("\n");
  if (formulas.at(-1) === "") {
    formulas.pop();
  }
  for (const target of TARGETS) {
    const converter = new mathconv.Converter({ source, target });
    const calls = [
      [
        "convert",
        () => {
          for (const formula of formulas) {
            mathconv.convert(formula, { source, target });
          }
        },
      ],
      ["convert_batch", () => converter.convertBatch(formulas)],
    ];
    for (const [call, convertFile] of calls) {
      convertFile();
      const seconds = [];
      for (let run = 0; run < Number(runs); run += 1) {
        seconds.push(secondsPerPass(convertFile));
      }
      const line = { call, file, pair: `${source}-${target}`, formulas: formulas.length, seconds };
      console.log(JSON.stringify(line));
    }
  }
}
