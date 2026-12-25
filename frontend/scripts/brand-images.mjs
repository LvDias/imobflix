// The icons and the picture of the link, in the colours of app/globals.css. Run it after a change: node scripts/brand-images.mjs
import { writeFile } from "node:fs/promises";
import { createElement } from "react";
import { ImageResponse } from "next/og.js";

const black = "#0f0f0f";
const gold = "#eac25a";

async function png(width, height, style, ...content) {
  const page = {
    display: "flex", flexDirection: "column", width: "100%", height: "100%", alignItems: "center",
    justifyContent: "center", background: black, color: gold, ...style,
  };
  const image = new ImageResponse(createElement("div", { style: page }, ...content), { width, height });
  return Buffer.from(await image.arrayBuffer());
}

// An "i" of two blocks: the one of the font is too thin at 16 px.
function letter(size) {
  const unit = size / 16;
  const block = (height) => createElement("div", { key: height, style: { width: 4 * unit, height: height * unit, background: gold } });
  return png(size, size, { gap: unit }, block(3), block(6));
}

// An .ico is a list of sizes followed by the PNGs.
async function ico(sizes) {
  const images = await Promise.all(sizes.map(letter));
  const header = Buffer.alloc(6 + 16 * sizes.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = header.length;
  sizes.forEach((size, index) => {
    const entry = 6 + 16 * index;
    header.writeUInt8(size, entry);
    header.writeUInt8(size, entry + 1);
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(images[index].length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += images[index].length;
  });
  return Buffer.concat([header, ...images]);
}

const app = new URL("../app/", import.meta.url);
await writeFile(new URL("favicon.ico", app), await ico([16, 32, 48]));
await writeFile(new URL("icon1.png", app), await letter(192));
await writeFile(new URL("icon2.png", app), await letter(512));
await writeFile(new URL("apple-icon.png", app), await letter(180));
await writeFile(new URL("opengraph-image.png", app), await png(1200, 630, { fontSize: 200, letterSpacing: "-0.02em" }, "Imobflix"));
