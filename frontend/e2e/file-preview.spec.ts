import type { Page } from "@playwright/test";
import { expect, test } from "./test";

/** One page, 200 by 300, painted red. */
function redPage() {
  const drawing = "1 0 0 rg 0 0 200 300 re f";
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents 4 0 R /Resources << >> >>",
    `<< /Length ${drawing.length} >>\nstream\n${drawing}\nendstream`,
  ];
  let text = "%PDF-1.4\n";
  const places = objects.map((object, index) => {
    const place = text.length;
    text += `${index + 1} 0 obj\n${object}\nendobj\n`;
    return `${String(place).padStart(10, "0")} 00000 n \n`;
  });
  const start = text.length;
  return Buffer.from(`${text}xref\n0 5\n0000000000 65535 f \n${places.join("")}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n${start}\n%%EOF`);
}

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
  await choose(page, "documento.pdf", "application/pdf", redPage());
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

test("a PDF that cannot be drawn keeps the icon, and the sending goes on", async ({ page }) => {
  await openGallery(page);
  const worker = page.waitForEvent("worker");
  await choose(page, "quebrado.pdf", "application/pdf", Buffer.from("%PDF-1.7 quebrado"));
  await worker;
  await expect.poll(() => page.workers().length).toBe(0);
  await expect(page.locator("canvas")).toBeHidden();
  await expect(page.getByText("quebrado.pdf")).toBeVisible();
  await expect(page.getByText("Enviando… 40%")).toBeVisible();
});
