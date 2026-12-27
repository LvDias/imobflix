import { randomUUID } from "node:crypto";
import type { BrowserContext, Locator } from "@playwright/test";
import { address, choose, expectOpens, photosOf, picture, statuses } from "./files";
import { bucketUrl } from "./stack";
import { button, call, expect, get, region, send, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

type Development = Schemas["DevelopmentDto"];
type Photo = Schemas["PropertyPhotoDto"];

const name = "Residencial Inventado";
const plan = "2 quartos";

async function launch(context: BrowserContext) {
  const { id } = await send<Development>(context, "POST", "/developments", {
    action_id: randomUUID(),
    name,
    developer_name: "Construtora Exemplo",
    category: "apartment",
    state: "GO",
    city: "Goiânia",
    district: "Setor Bueno",
  });
  const floorPlan = await send<Schemas["FloorPlanDto"]>(context, "POST", `/developments/${id}/floor-plans`, {
    action_id: randomUUID(),
    floor_plan: { name: plan, category: "apartment", availability: "available" },
  });
  const one = `/developments/${id}`;
  return { id, one, albums: [`${one}/photos`, `${one}/floor-plans/${floorPlan.id}/photos`] };
}

test("the images of a development and of a floor plan are prepared, ordered, described and removed", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  await page.emulateMedia({ reducedMotion: "reduce" });
  const { id, one } = await launch(context);
  const files = await photosOf(context, "tomato", "teal");
  const read = () => get<Development>(context, one);
  const status = async (address: string) => (await page.request.get(address)).status();
  const loads = async (image: Locator) => {
    await image.scrollIntoViewIfNeeded();
    await expect.poll(() => image.evaluate((element: HTMLImageElement) => element.naturalWidth)).toBeGreaterThan(0);
  };

  /** Sends two, puts the second first, gives it a caption, and removes the other. Returns the address of the one that stays. */
  async function useAlbum(album: Locator, altOf: (position: number) => string) {
    const rows = album.getByRole("listitem", { name: /^Imagem \d de \d$/ });
    const images = rows.getByRole("img");
    const ids = () => rows.evaluateAll((all) => all.map((row) => row.id));

    const [chooser] = await Promise.all([
      page.waitForEvent("filechooser"),
      album.getByRole("button", { name: "Adicionar imagens" }).click(),
    ]);
    await chooser.setFiles(files);
    await expect(album.getByText("Envio terminado.", { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(images).toHaveCount(2, { timeout: 60_000 });
    await expect(album.getByRole("img", { name: altOf(1) })).toHaveCount(1);
    await expect(rows.first()).toContainText("Capa");

    const addresses: string[] = [];
    for (const image of await images.all()) {
      await loads(image);
      const address = await image.evaluate((element: HTMLImageElement) => element.currentSrc);
      const { origin, pathname } = new URL(address);
      expect(origin).toBe(bucketUrl);
      expect(await status(address)).toBe(200);
      expect(await status(`${origin}${pathname}`)).toBe(403);
      addresses.push(address);
    }

    const [first, second] = await ids();
    await album.getByRole("button", { name: "Mais ações da imagem 1" }).click();
    await album.getByRole("button", { name: "Depois imagem 1" }).click();
    await expect(album.getByText("Imagem movida para a posição 2 de 2.")).toBeAttached();
    expect(await ids()).toEqual([second, first]);
    await expect(rows.first()).toContainText("Capa");

    await album.getByRole("button", { name: "Mais ações da imagem 1" }).click();
    await album.getByRole("button", { name: "Legenda da imagem 1" }).click();
    const form = page.getByRole("dialog", { name: "Legenda da imagem 1" });
    await form.getByRole("textbox", { name: "Legenda" }).fill("Perspectiva ilustrativa");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(form).toBeHidden();
    await expect(rows.first().getByRole("img", { name: "Perspectiva ilustrativa" })).toBeVisible();

    await album.getByRole("button", { name: "Remover imagem 2" }).click();
    const question = page.getByRole("alertdialog", { name: "Remover esta imagem?" });
    await question.getByRole("button", { name: "Remover imagem" }).click();
    await expect(rows).toHaveCount(1);
    expect(await ids()).toEqual([second]);
    await expect.poll(() => status(addresses[0]), { timeout: 60_000 }).toBe(404);
    expect(await status(addresses[1])).toBe(200);
    return { id: second, address: addresses[1] };
  }

  await page.goto(`/imoveis/empreendimentos/${id}`);
  const plans = page.getByRole("region", { name: "Plantas e preços", exact: true });

  const photo = await test.step("the ones of the development", async () => {
    expect((await read()).missing).toContain("photos");
    const album = page.getByRole("region", { name: "Imagens", exact: true });
    const kept = await useAlbum(album, (position) => `Imagem ${position} de ${name}`);
    expect((await read()).missing).not.toContain("photos");
    return kept;
  });

  const drawing = await test.step("the ones of the floor plan, in their sheet", async () => {
    await button(page, `Mais ações ${plan}`).click();
    await button(page, `Imagens (0) ${plan}`).click();
    const album = page.getByRole("dialog", { name: `Imagens da planta ${plan}` });
    const kept = await useAlbum(album, (position) => `Planta ${plan}, imagem ${position}`);
    await expect(album.getByRole("link", { name: /Perspectiva ilustrativa/ })).toHaveAttribute("target", "_blank");
    await page.keyboard.press("Escape");
    await expect(album).toBeHidden();
    await expect(button(page, `Imagens (1) ${plan}`)).toBeFocused();
    await loads(plans.locator("img"));
    return kept;
  });

  await test.step("each one has its own cover, which stays after a reload", async () => {
    await page.reload();
    await loads(plans.locator("img"));
    const [floorPlan] = (await read()).floor_plans;
    expect(floorPlan).toMatchObject({ photos_count: 1, cover: { id: drawing.id } });

    await page.goto("/imoveis/empreendimentos");
    const card = page.getByRole("listitem").filter({ has: page.getByRole("link", { name, exact: true }) });
    await loads(card.locator("img"));
    const [summary] = await get<Schemas["DevelopmentSummaryDto"][]>(context, "/developments");
    expect(summary.cover?.id).toBe(photo.id);
  });

  await test.step("a removed floor plan takes its images from the storage, and no other", async () => {
    await page.goto(`/imoveis/empreendimentos/${id}`);
    await button(page, `Mais ações ${plan}`).click();
    await button(page, `Remover ${plan}`).click();
    await page.getByRole("alertdialog", { name: `Remover a planta ${plan}?` }).getByRole("button", { name: "Remover" }).click();
    await expect(page.getByText("Planta removida.")).toBeVisible();
    await expect.poll(() => status(drawing.address), { timeout: 60_000 }).toBe(404);
    expect(await status(photo.address)).toBe(200);
  });
});

test("another account cannot see, send or change the images", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const { albums } = await launch(context);
  const [file, other] = await photosOf(context, "tomato", "teal");
  const toSend = (album: string) => `${album}?action_id=${randomUUID()}&batch_id=${randomUUID()}&place=1`;
  const stranger = await newContext();
  await signUpOwner(stranger, "Bruno");

  for (const album of albums) {
    const { id } = await send<Photo>(context, "POST", toSend(album), file.buffer);
    const state = async () => {
      const { body } = await call<Schemas["PropertyPhotoListResponse"]>(context, "GET", album);
      const photos = body.data.map(({ caption, id, is_cover, status }) => ({ caption: caption ?? null, id, is_cover, status }));
      return { version: body.meta.version, photos };
    };
    // Ready first: the preparation changes the album by itself.
    await expect.poll(async () => (await state()).photos[0].status, { timeout: 60_000 }).toBe("ready");
    const before = await state();

    const attempts: [string, string, unknown?][] = [
      ["GET", album],
      ["POST", toSend(album), other.buffer],
      ["PUT", `${album}/order`, { version: before.version, photo_ids: [id] }],
      ["PATCH", `${album}/${id}`, { caption: "Texto de outra conta" }],
      ["POST", `${album}/${id}/preparation`],
      ["DELETE", `${album}/${id}`],
    ];
    for (const [method, path, data] of attempts) {
      expect((await call(stranger, method, path, data)).status, `${method} ${path}`).toBe(404);
    }
    expect(await state()).toEqual(before);
  }
});

test("a file of a development is sent, opened and removed, and another account never reaches it", async ({ page, context, newContext }) => {
  await signUpOwner(context, "Ana");
  const { id, one } = await launch(context);
  const stranger = await newContext();
  await signUpOwner(stranger, "Bruno");
  const book = picture("book-inventado.png");

  await page.goto(`/imoveis/empreendimentos/${id}`);
  const files = region(page, "Arquivos");
  await files.getByLabel("Tipo do documento").selectOption("Book");
  await choose(page, files.getByRole("button", { name: "Escolher arquivo" }), book);
  await expect(files.getByRole("listitem")).toHaveCount(1);
  await expectOpens(page, files.getByRole("button", { name: `Abrir ${book.name} (nova aba)` }), book);

  const [file] = await get<Schemas["DevelopmentFileDto"][]>(context, `${one}/files`);
  const path = `${one}/files/${file.id}`;
  for (const [method, at] of [["GET", `${one}/files`], ["POST", `${path}/reveals`], ["POST", `${path}/previews`], ["DELETE", path]]) {
    expect((await call(stranger, method, at)).status, `${method} ${at}`).toBe(404);
  }

  const url = await address(context, path);
  expect(await statuses(page.request, [url])).toEqual([200]);
  await files.getByRole("button", { name: `Remover ${book.name}` }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).click();
  await expect(files.getByText("Nenhum arquivo.")).toBeVisible();
  expect(await statuses(page.request, [url])).toEqual([404]);
});
