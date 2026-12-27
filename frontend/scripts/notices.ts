import { existsSync, readdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

// Writes public/licencas.txt, the licences of the code of others that the site sends to the browser:
//   pnpm gen:notices
// A package with no text, or with a licence that nobody read yet, stops it. Read it first: does it only ask for its notice?

export const noticesFile = "public/licencas.txt";

const heading = `Licenças de terceiros

Este site usa código, ícones e fontes de letra feitos por outras pessoas e empresas.
Cada bloco abaixo traz os nomes do que usamos e a licença, no idioma original.
`;

type Notice = { name: string; license: string; text: string };
type Package = { name: string; license?: string; dependencies?: object; peerDependencies?: object; peerDependenciesMeta?: Record<string, { optional?: boolean }> };

const onlyAskForTheNotice = new Set(["0BSD", "Apache-2.0", "BSD-3-Clause", "ISC", "MIT"]);

// In `devDependencies`, but part of the CSS.
const inTheCss = ["tailwindcss", "tw-animate-css"];

// What Next runs on the server or in the build. `client-only` is an empty file, and `@types/` has no code.
const neverSent: Record<string, string[]> = {
  next: ["@next/env", "@next/safe-image-optimization", "baseline-browser-mapping", "caniuse-lite", "client-only", "postcss"],
  "styled-jsx": ["client-only"],
};

// Next brings its own copy of these.
const insideNext = ["buffer", "process", "react", "react-dom", "react-server-dom-turbopack", "scheduler"];

// `pdfjs-dist` also brings these in what we send, already minified. Its other folders in `wasm/` are not sent.
const insidePdf: Record<string, Omit<Notice, "text"> & { file: string }> = {
  brotli: { name: "Brotli", license: "MIT", file: "scripts/notices/brotli.txt" },
  "core-js": { name: "core-js", license: "MIT", file: "scripts/notices/core-js.txt" },
  jbig2: { name: "pdf.js.jbig2", license: "Apache-2.0", file: "node_modules/pdfjs-dist/wasm/LICENSE_PDFJS_JBIG2" },
  openjpeg: { name: "pdf.js.openjpeg", license: "BSD-2-Clause", file: "node_modules/pdfjs-dist/wasm/LICENSE_PDFJS_OPENJPEG" },
  qcms: { name: "pdf.js.qcms", license: "MIT", file: "node_modules/pdfjs-dist/wasm/LICENSE_PDFJS_QCMS" },
};

// Pieces that came without their text, or that are not packages: the fonts, the components copied from shadcn/ui, and what
// `next` and `qrcode.react` have inside.
const byHand = [
  { name: "core-js", license: "MIT", file: "core-js.txt" },
  { name: "Federo", license: "OFL-1.1", file: "../../app/(site)/fonts/OFL.txt" },
  { name: "Geist", license: "OFL-1.1", file: "geist.txt" },
  { name: "Node.js (url.format)", license: "MIT", file: "node.txt" },
  { name: "object-assign", license: "MIT", file: "object-assign.txt" },
  { name: "QR Code generator library", license: "MIT", file: "qr-code-generator.txt" },
  { name: "shadcn/ui", license: "MIT", file: "shadcn-ui.txt" },
  { name: "whatwg-fetch", license: "MIT", file: "whatwg-fetch.txt" },
];

const readPackage = (folder: string): Package => JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));

function folderOf(name: string, from: string): string {
  const folder = join(from, "node_modules", name);
  if (existsSync(join(folder, "package.json"))) return realpathSync(folder);
  if (dirname(from) === from) throw new Error(`${name} is not installed.`);
  return folderOf(name, dirname(from));
}

function textOf(name: string, folder: string) {
  const files = readdirSync(folder).filter((file) => /^(licen[sc]e|notice|copying|copyright)/i.test(file));
  const text = files
    .sort()
    .map((file) => readFileSync(join(folder, file), "utf8").replaceAll("\r\n", "\n").trim())
    .join("\n\n");
  if (!text) throw new Error(`${name} has no licence text. Find it in its repository and add it to byHand.`);
  return text;
}

export function packageNotices(root: string, names: string[]): Notice[] {
  const found = new Map<string, Notice>();
  // `optionalDependencies` are left out: they are programs of one system, for the server.
  const visit = (name: string, from: string) => {
    const folder = folderOf(name, from);
    if (found.has(folder)) return;
    const { license = "none", dependencies, peerDependencies, peerDependenciesMeta } = readPackage(folder);
    if (!license.split(" AND ").every((part) => onlyAskForTheNotice.has(part))) throw new Error(`${name} has a licence that nobody read yet: ${license}.`);
    found.set(folder, { name, license, text: textOf(name, folder) });
    const peers = Object.keys(peerDependencies ?? {}).filter((peer) => !peerDependenciesMeta?.[peer]?.optional);
    for (const next of [...Object.keys(dependencies ?? {}), ...peers]) {
      if (!next.startsWith("@types/") && !neverSent[name]?.includes(next)) visit(next, folder);
    }
  };
  for (const name of names) visit(name, root);
  return [...found.values()];
}

export function pdfNotices(sources: string[]): Notice[] {
  const pieces = sources.map((source) => /\/(?:external|node_modules)\/((?:@[^/]+\/)?[^/]+)\//.exec(source)?.[1]);
  return [...new Set(pieces.filter((piece) => piece !== undefined))].map((piece) => {
    if (!Object.hasOwn(insidePdf, piece)) throw new Error(`pdfjs-dist brings ${piece}, which nobody read yet: add it to insidePdf.`);
    const { name, license, file } = insidePdf[piece];
    return { name, license, text: readFileSync(file, "utf8").trim() };
  });
}

export function fileOf(notices: Notice[]) {
  const groups = new Map<string, Set<string>>();
  for (const { name, license, text } of notices) {
    const terms = `Licença: ${license}\n\n${text}\n`;
    groups.set(terms, (groups.get(terms) ?? new Set()).add(name));
  }
  const blocks = [...groups].map(([terms, names]) => `${[...names].sort().map((name) => `- ${name}\n`).join("")}\n${terms}`);
  return [heading, ...blocks.sort()].join(`\n${"=".repeat(80)}\n\n`);
}

export function siteNotices() {
  const { dependencies = {} } = readPackage(".");
  const next = folderOf("next", process.cwd());
  const pdf = ["pdf", "pdf.renderer", "pdf.worker"].flatMap(
    (part): string[] => JSON.parse(readFileSync(`node_modules/pdfjs-dist/legacy/build/${part}.mjs.map`, "utf8")).sources,
  );
  return fileOf([
    ...packageNotices(process.cwd(), [...Object.keys(dependencies), ...inTheCss]),
    ...insideNext.map((name) => ({ name, license: "MIT", text: textOf(name, join(next, "dist/compiled", name)) })),
    ...pdfNotices(pdf),
    ...byHand.map(({ name, license, file }) => ({
      name,
      license,
      text: readFileSync(join("scripts/notices", file), "utf8").trim(),
    })),
  ]);
}

if (import.meta.main) writeFileSync(noticesFile, siteNotices());
