import type { Page } from "@playwright/test";
import { onePage } from "./one-page";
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

// A black square as a copier writes it, in CCITT group 4, which is not decoded here.
const scan = "q 200 0 0 300 0 0 cm BI /W 8 /H 8 /BPC 1 /CS /G /F [/AHx /CCF] /DP [null << /K -1 /Columns 8 /Rows 8 >>] ID 26A2FFFE002002> EI Q";

for (const [what, file] of [["broken", Buffer.from("%PDF-1.7 quebrado")], ["blank", onePage("")], ["scanned", onePage(scan)]] as const) {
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
