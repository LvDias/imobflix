import type { Page } from "@playwright/test";
import { bucketUrl } from "./stack";
import { auditRecords, button, expect, get, heading, signUpOwner, test, type Schemas } from "./test";

const fileInput = (page: Page, name: string) => page.getByRole("group", { name }).locator("input[type=file]");

async function loadedImage(page: Page, name: string) {
  const image = page.getByRole("img", { name });
  await expect.poll(() => image.evaluate((node: HTMLImageElement) => node.naturalWidth)).toBeGreaterThan(0);
  const url = await image.getAttribute("src");
  expect(url).toContain(`${bucketUrl}/`);
  return url as string;
}

test("photo and CRECI card go to the private bucket, and each reveal is in the record of the person", async ({ page, context, request }) => {
  const ana = await signUpOwner(context, "Ana");
  const cpf = ana.cpf.replace(/(...)(...)(...)(..)/, "$1.$2.$3-$4");
  await page.goto("/configuracoes/perfil?etapa=identificacao");
  const picture = await page.screenshot();
  const png = { name: "foto.png", mimeType: "image/png", buffer: picture };
  const reveals = async () =>
    (await get<Schemas["SecurityEventDto"][]>(context, "/me/security-events?per_page=100")).filter(({ event }) => event === "profile_revealed").length;

  await test.step("a file that only pretends to be an image is refused", async () => {
    await fileInput(page, "Foto de perfil").setInputFiles({ ...png, buffer: Buffer.from("not an image") });
    await expect(page.getByText("Este arquivo não é uma imagem JPG, PNG ou WebP.")).toBeVisible();
  });

  await test.step("the photo opens in the browser, only through the signed address", async () => {
    await fileInput(page, "Foto de perfil").setInputFiles(png);
    await expect(page.getByText("Foto salva.")).toBeVisible();
    const url = await loadedImage(page, "Sua foto de perfil");
    expect((await request.get(url)).status()).toBe(200);
    expect((await request.get(url.split("?")[0])).status()).toBe(403);
  });

  await test.step("the CPF comes masked from the workspace and is revealed on request", async () => {
    await expect(page.getByRole("main")).not.toContainText(cpf);
    expect(await reveals()).toBe(0);
    await button(page, "Mostrar CPF").click();
    await expect(page.getByText(cpf)).toBeVisible();
    expect(await reveals()).toBe(1);
    await button(page, "Ocultar CPF").click();
    await expect(page.getByText(cpf)).toHaveCount(0);
  });

  await test.step("the CRECI card is shown only on request, with a record", async () => {
    await page.getByLabel("Nome profissional").fill("Ana Corretora");
    await button(page, "Salvar e continuar").click();
    await expect(heading(page, "Etapa 2 de 6: CRECI", 2)).toBeFocused();
    await fileInput(page, "Foto da carteira").setInputFiles(png);
    await expect(page.getByText("Foto salva.")).toBeVisible();
    await expect(page.getByRole("img", { name: "Sua carteira do CRECI" })).toHaveCount(0);
    await button(page, "Ver foto").click();
    await loadedImage(page, "Sua carteira do CRECI");
    expect(await reveals()).toBe(2);
    expect((await auditRecords(context)).filter(({ entity }) => entity === "profile")).toEqual([]);
  });

  await test.step("the CRECI stops missing once it is active", async () => {
    await page.getByLabel("Estado (UF)").selectOption("SP");
    await page.getByLabel("Número do CRECI").fill("123456-F");
    await page.getByLabel("Tipo", { exact: true }).selectOption("individual");
    await page.getByLabel("Situação").selectOption("active");
    await button(page, "Salvar e continuar").click();
    await expect(heading(page, /^Etapa 3 de 6/, 2)).toBeFocused();
    const { data } = await (await context.request.get("/api/profile")).json();
    expect(data.missing_publishing_items.toSorted()).toEqual(["address", "service_area"]);
  });
});
