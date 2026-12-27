import { deflateSync } from "node:zlib";
import type { Page } from "@playwright/test";
import { onePage, scan } from "./one-page";
import { expect, test } from "./test";

async function openGallery(page: Page) {
  const refused: string[] = [];
  await page.exposeFunction("reportRefused", (violation: string) => refused.push(violation));
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", ({ effectiveDirective, blockedURI }) => {
      (window as unknown as { reportRefused: (violation: string) => void }).reportRefused(`${effectiveDirective} ${blockedURI}`);
    });
  });
  await page.route("**/api/members?*", (route) => route.fulfill({ json: { data: [], meta: { page: 1, per_page: 100, total: 0 } } }));
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/componentes/clientes");
  await page.getByLabel("Tipo do documento").selectOption("CPF");
  return refused;
}

const choose = (page: Page, name: string, mimeType: string, buffer: Buffer) =>
  page.locator("input[type=file]").setInputFiles({ name, mimeType, buffer });

const middleOf = (page: Page) =>
  page.locator("canvas").evaluate((canvas: HTMLCanvasElement) => {
    const { data } = canvas.getContext("2d")!.getImageData(canvas.width / 2, canvas.height / 2, 1, 1);
    return [...data];
  });

test("the first page of a PDF and a photo are drawn under the security policy, while they are sent", async ({ page }) => {
  const refused = await openGallery(page);
  await choose(page, "documento.pdf", "application/pdf", onePage("1 0 0 rg 0 0 200 300 re f"));
  await expect(page.locator("canvas")).toBeVisible();
  expect(await middleOf(page)).toEqual([255, 0, 0, 255]);
  await expect(page.getByText("documento.pdf")).toBeVisible();
  await expect(page.getByText("Enviando… 40%")).toBeVisible();

  await page.getByRole("button", { name: "Cancelar envio" }).click();
  await expect(page.locator("canvas")).toHaveCount(0);
  const photo = await page.evaluate(() => {
    const canvas = Object.assign(document.createElement("canvas"), { width: 300, height: 200 });
    const context = canvas.getContext("2d")!;
    context.fillStyle = "rgb(0, 0, 255)";
    context.fillRect(0, 0, 300, 200);
    return canvas.toDataURL("image/png").split(",")[1];
  });
  await choose(page, "foto.png", "image/png", Buffer.from(photo, "base64"));
  await expect(page.locator("canvas")).toBeVisible();
  expect(await middleOf(page)).toEqual([0, 0, 255, 255]);
  expect(refused).toEqual([]);
});

const text = "BT /F1 24 Tf 20 150 Td (Contrato) Tj ET";
const letters = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";
const image = "/Type /XObject /Subtype /Image /Width 8 /Height 8 /BitsPerComponent 1 /ColorSpace /DeviceGray";
const scanWithText = onePage(`q 200 0 0 300 0 0 cm /Scan Do Q ${text}`, {
  resources: "/XObject << /Scan 5 0 R >> /Font << /F1 6 0 R >>",
  others: [
    `<< ${image} /Filter [/ASCIIHexDecode /CCITTFaxDecode] /DecodeParms [null << /K -1 /Columns 8 /Rows 8 >>] /Length 17 >>\nstream\n26A2FFFE002002>  \nendstream`,
    letters,
  ],
});

for (const [what, file] of [
  ["broken", Buffer.from("%PDF-1.7 quebrado")],
  ["blank", onePage("")],
  ["scanned", onePage(scan)],
  // As the ones of a copier that reads the letters: the sheet is an image, and the text is over it.
  ["scanned with text", scanWithText],
] as const) {
  test(`a ${what} PDF keeps the icon, and the sending goes on`, async ({ page }) => {
    await openGallery(page);
    const worker = page.waitForEvent("worker");
    await choose(page, "sem-desenho.pdf", "application/pdf", file);
    await worker;
    await expect.poll(() => page.workers().length).toBe(0);
    await expect(page.locator("canvas")).toBeHidden();
    await expect(page.getByText("sem-desenho.pdf")).toBeVisible();
    await expect(page.getByText("Enviando… 40%")).toBeVisible();
  });
}

// Memory limits. The same page is drawn below each one.
const square = "1 0 0 rg 0 0 200 300 re f";
const packed = (content: string) => {
  const hex = deflateSync(content).toString("hex");
  return `<< /Filter [/ASCIIHexDecode /FlateDecode] /Length ${hex.length + 1} >>\nstream\n${hex}>\nendstream`;
};
const limits = {
  bytes: (millions: number) => onePage("", { content: packed(`${" ".repeat(millions * 1_000_000)}${square}`) }),
  objects: (thousands: number) => onePage(square, { resources: `/Extra [${"<<>>".repeat(thousands * 1000)}]` }),
  steps: (thousands: number) => onePage("", { content: packed(`${"1 w ".repeat(thousands * 1000)}${square}`) }),
  numbers: (thousands: number) => onePage("", { content: packed(`${"0 0 1 1 re f ".repeat(thousands * 1000)}${square}`) }),
  "one drawing": (thousands: number) => onePage("", { content: packed(`0 0 m ${"1 1 l ".repeat(thousands * 1000)}f ${square}`) }),
};

for (const [what, below, above] of [
  ["bytes", 20, 90],
  ["objects", 60, 130],
  ["steps", 200, 450],
  ["numbers", 100, 300],
  ["one drawing", 20, 50],
] as const) {
  test(`the memory limit of a PDF, in ${what}, ends its worker by itself`, async ({ page }) => {
    // Only the worker itself can end now.
    await page.addInitScript(() => {
      Worker.prototype.terminate = () => {};
    });
    let ended = 0;
    page.on("worker", (worker) => worker.on("close", () => (ended += 1)));
    await openGallery(page);
    await choose(page, "no-limite.pdf", "application/pdf", limits[what](below));
    await expect(page.locator("canvas")).toBeVisible();
    expect(await middleOf(page)).toEqual([255, 0, 0, 255]);
    expect(ended).toBe(0);

    await page.getByRole("button", { name: "Cancelar envio" }).click();
    await choose(page, "acima.pdf", "application/pdf", limits[what](above));
    await expect.poll(() => ended, { timeout: 9_000 }).toBe(1);
    await expect(page.locator("canvas")).toBeHidden();
    await expect(page.getByText("Enviando… 40%")).toBeVisible();
  });
}

test("a PDF past a memory limit keeps the icon, and never shows the half that was already drawn", async ({ page }) => {
  await openGallery(page);
  const worker = page.waitForEvent("worker");
  await choose(page, "acima.pdf", "application/pdf", onePage("", { content: packed(`${square} ${"1 w ".repeat(450_000)}`) }));
  await worker;
  await expect.poll(() => page.workers().length).toBe(0);
  await expect(page.locator("canvas")).toBeHidden();
  await expect(page.getByText("Enviando… 40%")).toBeVisible();
});

test("a PDF is never drawn in the page itself, not even by a browser that cannot do it elsewhere", async ({ page }) => {
  await page.addInitScript(() => {
    Reflect.deleteProperty(window, "OffscreenCanvas");
  });
  await openGallery(page);
  const worker = page.waitForEvent("worker");
  await choose(page, "documento.pdf", "application/pdf", onePage(square));
  await worker;
  await expect.poll(() => page.workers().length).toBe(0);
  await expect(page.locator("canvas")).toBeHidden();
  await expect(page.getByText("Enviando… 40%")).toBeVisible();
});

test("the workers of a PDF have no way around their memory limits", async ({ page }) => {
  await page.addInitScript(() => {
    Worker.prototype.terminate = () => {};
  });
  await openGallery(page);
  await choose(page, "documento.pdf", "application/pdf", onePage(square));
  await expect(page.locator("canvas")).toBeVisible();
  expect(page.workers()).toHaveLength(2);
  for (const worker of page.workers()) {
    expect(
      await worker.evaluate(() => [typeof DecompressionStream, typeof (self as { ImageDecoder?: unknown }).ImageDecoder]),
    ).toEqual(["undefined", "undefined"]);
  }
});
