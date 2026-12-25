import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { bucketUrl } from "./stack";
import { expect, region, send, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

/** A real photo for the server to prepare, each one of its color. */
async function photosOf(context: BrowserContext, ...colors: string[]) {
  const page = await context.newPage();
  const files = [];
  for (const color of colors) {
    await page.setContent(`<body style="background: ${color}">`);
    files.push({ name: `foto-${color}.png`, mimeType: "image/png", buffer: await page.screenshot() });
  }
  await page.close();
  return files;
}

const photos = (page: Page) => region(page, "Fotos").getByRole("listitem", { name: /^Foto \d de \d$/ });
const idsOf = (page: Page) => photos(page).evaluateAll((rows) => rows.map(({ id }) => id));

test("photos sent on the screen are prepared, open by a signed address, change places and leave the storage", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const property = await send<Schemas["PropertyDto"]>(context, "POST", "/properties", {
    action_id: randomUUID(),
    purpose: "sale",
    category: "apartment",
    state: "GO",
    city: "Goiânia",
    district: "Setor Inventado",
  } satisfies Schemas["RegisterPropertyBody"]);
  const files = await photosOf(context, "tomato", "teal");
  await page.goto(`/imoveis/${property.id}`);
  const section = region(page, "Fotos");
  const images = section.getByRole("img", { name: /^Foto \d$/ });

  await test.step("sends two and waits until they are ready", async () => {
    const [chooser] = await Promise.all([
      page.waitForEvent("filechooser"),
      section.getByRole("button", { name: "Adicionar fotos" }).click(),
    ]);
    await chooser.setFiles(files);
    await expect(section.getByText("Envio terminado.", { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(photos(page)).toHaveCount(2);
    await expect(images).toHaveCount(2, { timeout: 60_000 });
    await expect(section.getByText("Preparando…")).toHaveCount(0);
  });

  const addresses: string[] = [];
  await test.step("each image opens in the page, only by the signed address of the storage", async () => {
    for (const image of await images.all()) {
      await image.scrollIntoViewIfNeeded();
      await expect.poll(() => image.evaluate((element: HTMLImageElement) => element.naturalWidth)).toBeGreaterThan(0);
      const address = await image.evaluate((element: HTMLImageElement) => element.currentSrc);
      const { origin, pathname } = new URL(address);
      expect(origin).toBe(bucketUrl);
      expect((await page.request.get(address)).status()).toBe(200);
      expect((await page.request.get(`${origin}${pathname}`)).status()).toBe(403);
      addresses.push(address);
    }
  });

  const [first, second] = await idsOf(page);
  await test.step("the order changes and stays after a reload", async () => {
    await section.getByRole("button", { name: "Depois foto 1" }).click();
    await expect(section.getByText("Foto movida para a posição 2 de 2.")).toBeAttached();
    expect(await idsOf(page)).toEqual([second, first]);
    await page.reload();
    await expect(photos(page)).toHaveCount(2);
    expect(await idsOf(page)).toEqual([second, first]);
    await expect(photos(page).first()).toContainText("Capa");
  });

  await test.step("a removed photo leaves the property and the storage, and the other one stays", async () => {
    await section.getByRole("button", { name: "Remover foto 1" }).click();
    const question = page.getByRole("alertdialog", { name: "Remover esta foto?" });
    await question.getByRole("button", { name: "Remover foto" }).click();
    await expect(page.getByText("Foto removida.")).toBeVisible();
    await expect(photos(page)).toHaveCount(1);
    expect(await idsOf(page)).toEqual([first]);
    await expect
      .poll(async () => (await page.request.get(addresses[1])).status(), { timeout: 60_000 })
      .toBe(404);
    expect((await page.request.get(addresses[0])).status()).toBe(200);
  });
});
