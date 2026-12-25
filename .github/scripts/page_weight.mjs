// Run in frontend/, after a build: `weigh <name>` keeps the weight of each page, and `compare` prints them side by side.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

const [command, name] = process.argv.slice(2);
const kept = (which) => join(tmpdir(), `page-weight-${which}.json`);
const kb = (bytes) => (bytes / 1024).toFixed(1);

function weigh() {
  // The list of files is the one that Next itself makes for each page.
  const printed = execFileSync("node_modules/.bin/next", ["internal", "static-routes-info", "--json", "--files"], {
    encoding: "utf8",
    maxBuffer: 256 * 1024 * 1024,
  });
  const { routes } = JSON.parse(printed.slice(printed.indexOf("{")));
  const files = new Map();
  const read = (file) => {
    if (!files.has(file)) {
      const content = readFileSync(join(".next", file));
      files.set(file, {
        bytes: gzipSync(content).length,
        // A Polish word of zod, and a class that only recharts writes.
        hasLanguages: content.includes("znaków") || content.includes("znak\\xf3w"),
        hasChart: content.includes("recharts-zIndex-layer"),
      });
    }
    return files.get(file);
  };
  const pages = routes
    .filter(({ type }) => type === "app-page")
    .map(({ route, clientJs }) => {
      const each = clientJs.files.map(read);
      return {
        route,
        count: each.length,
        bytes: each.reduce((sum, { bytes }) => sum + bytes, 0),
        hasLanguages: each.some((file) => file.hasLanguages),
        hasChart: each.some((file) => file.hasChart),
      };
    });
  if (!pages.length || pages.some(({ bytes }) => !bytes)) throw new Error("A page without files: the format changed.");
  writeFileSync(kept(name), JSON.stringify(pages));
  console.log(`${name}: ${pages.length} pages, ${files.size} files, ${kb([...files.values()].reduce((sum, { bytes }) => sum + bytes, 0))} KB gzip`);
  for (const [file, { bytes, hasChart, hasLanguages }] of files) {
    if (hasLanguages || hasChart) console.log(`  ${kb(bytes)} KB ${file}${hasLanguages ? " languages of zod" : ""}${hasChart ? " chart" : ""}`);
  }
}

function compare() {
  const [today, zod, chart] = ["today", "zod", "chart"].map((which) =>
    existsSync(kept(which)) ? JSON.parse(readFileSync(kept(which), "utf8")) : undefined,
  );
  if (!today) throw new Error("The build as it is was not weighed.");
  const less = (others, page) => {
    const other = others?.find(({ route }) => route === page.route);
    return other ? kb(page.bytes - other.bytes) : "?";
  };
  console.log("KB gzip | files | less without the languages of zod | less without the chart | page");
  for (const page of today.sort((one, other) => other.bytes - one.bytes)) {
    console.log([kb(page.bytes), page.count, less(zod, page), less(chart, page), page.route].join(" | "));
  }
  const count = (key) => today.filter((page) => page[key]).length;
  console.log(`\nLanguages of zod in the build: ${count("hasLanguages") ? `yes, in ${count("hasLanguages")} pages` : "no"}`);
  console.log(`Chart: in ${count("hasChart")} pages`);
}

if (command === "weigh" && name) weigh();
else if (command === "compare") compare();
else throw new Error("Use: weigh <name> | compare");
