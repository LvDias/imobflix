import AxeBuilder from "@axe-core/playwright";
import type { FrameLocator, Page } from "@playwright/test";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { openOwnSite } from "./site-templates-api";
import { templates } from "./site-templates-looks";
import { expect, test } from "./test";

const choice = "/meu-site/modelos";
const looks = templates.map(({ name, look }) => ({ name, key: look.from.ready }));
const accents = ["black", "gray", "red", "orange", "mustard", "green", "blue", "purple", "pink"];

const drawing = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 3"><rect width="4" height="3" fill="#9db4a0"/></svg>';

test.beforeEach(({ context }) =>
  context.route(/\/api\/public\/site-(photos|portraits)\//, (route) => route.fulfill({ contentType: "image/svg+xml", body: drawing })),
);

const thumbnail = (page: Page, name: string) => page.getByRole("link", { name: new RegExp(`^${name} `) });
const h1 = (page: Page | FrameLocator) => page.getByRole("heading", { level: 1 });
const use = (page: Page) => page.getByRole("button", { name: "Usar no meu site" });

async function expectOrderOfHeadings(page: Page) {
  const levels = await page.getByRole("heading").evaluateAll((all) => all.map((each) => Number(each.tagName.slice(1))));
  expect(levels[0]).toBe(1);
  expect(levels.filter((level) => level === 1)).toHaveLength(1);
  expect(levels.every((level, index) => index === 0 || level <= levels[index - 1] + 1)).toBe(true);
}

// The page of a site that does not exist also has a title, and would pass the rest.
async function openSite(page: Page, address: string) {
  await page.goto(address);
  await expect(page.getByRole("banner")).toContainText("Ana Exemplo");
  await expect(h1(page)).toBeVisible();
}

async function expectPageOfSite(page: Page, address: string) {
  await openSite(page, address);
  await page.evaluate(() => document.fonts.ready.then(() => {}));
  const { violations } = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]).analyze();
  expect(violations).toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
  await expectOrderOfHeadings(page);
}

for (const { key, name } of looks) {
  for (const width of [320, 360, 768, 1280]) {
    test(`${name} is accessible and fits at ${width}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      for (const path of ["", "/contato"]) await expectPageOfSite(page, `/corretor/modelo-${key}${path}`);
    });
  }

  test(`${name} is accessible in the nine colours`, async ({ page }) => {
    test.slow();
    await page.setViewportSize({ width: 360, height: 800 });
    for (const accent of accents) await expectPageOfSite(page, `/corretor/modelo-${key}-${accent}`);
  });

  test(`${name} loses nothing with large text`, async ({ page }) => {
    await largeText(page);
    for (const path of ["", "/contato"]) {
      await openSite(page, `/corretor/modelo-${key}${path}`);
      // A long presentation is shortened on purpose: the link below it opens the whole text.
      const shortened = page.locator(".line-clamp-8");
      if (await shortened.count()) {
        await expect(page.getByRole("link", { name: "Mais sobre Ana Exemplo" })).toHaveAttribute("href", /\/sobre$/);
        await shortened.evaluate((text) => text.classList.remove("line-clamp-8"));
      }
      await expectNothingLost(page);
    }
  });

  test(`${name} has in every page what cannot leave`, async ({ page }) => {
    for (const path of ["", "/imoveis", "/imoveis/apartamento-im-0042", "/sobre", "/contato"]) {
      await page.goto(`/corretor/modelo-${key}${path}`);
      for (const place of [page.getByRole("banner"), page.getByRole("contentinfo")]) {
        await expect(place).toContainText("Ana Exemplo");
        await expect(place).toContainText("Corretor(a) de imóveis · CRECI-GO 00000");
      }
      const menu = page.getByRole("navigation", { name: "Páginas do site" });
      await expect(menu.getByRole("link")).toHaveText(["Imóveis", "Sobre", "Contato"]);
      const footer = page.getByRole("contentinfo");
      await expect(footer).toContainText("As informações podem mudar sem aviso.");
      await expect(footer.getByRole("link", { name: /^Como o Imobflix trata os dados/ })).toHaveAttribute("href", "/privacidade");
      if (/contato|im-0042/.test(path)) await expect(page.getByRole("checkbox", { name: /^Autorizo Ana Exemplo/ })).toBeVisible();
    }
    await page.goto(`/corretor/modelo-${key}`);
    await expect(page.getByRole("main").getByRole("link", { name: "Pedir contato" }).last()).toBeVisible();
  });
}

for (const colorScheme of ["light", "dark"] as const) {
  for (const width of [320, 360, 768, 1280]) {
    test(`the choice and the preview are accessible at ${width}, ${colorScheme}`, async ({ page, context }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await openOwnSite(context);
      await page.goto(choice);
      await expect(thumbnail(page, "Vitrine")).toBeVisible();
      await expectAccessible(page, width);
      const [first, second] = await page.locator("main li a").evaluateAll((all) => all.map((each) => each.getBoundingClientRect().top));
      expect(first).toBe(second);
      await thumbnail(page, "Bairros").click();
      await expect(h1(page)).toHaveText("Ana Exemplo");
      await expectAccessible(page, width);
      for (const button of await page.getByRole("group", { name: /^Prévia/ }).getByRole("button").all()) {
        expect((await button.boundingBox())!.height).toBeGreaterThanOrEqual(width < 768 ? 44 : 36);
      }
    });
  }
}

test("with large text the thumbnails are one below the other, and nothing is lost", async ({ page, context }) => {
  await largeText(page);
  await openOwnSite(context, { state: "on" });
  await page.goto(choice);
  await expect(thumbnail(page, "Vitrine")).toBeVisible();
  await expectNothingLost(page);
  const lefts = await page.locator("main li a").evaluateAll((all) => all.map((each) => each.getBoundingClientRect().left));
  expect(new Set(lefts).size).toBe(1);
  await thumbnail(page, "Apresentação").click();
  await expect(h1(page)).toHaveText("Ana Exemplo");
  // Shortened on purpose, as in the scene of the site.
  await page.locator(".line-clamp-8").evaluate((text) => text.classList.remove("line-clamp-8"));
  await expectNothingLost(page);
  await use(page).click();
  await expect(page.getByRole("alertdialog")).toBeVisible();
  await expectNothingLost(page, page.getByRole("button", { name: "Usar agora" }));
});

test("choosing changes nothing before “Usar no meu site”, and the notice goes back", async ({ page, context }) => {
  const { sent } = await openOwnSite(context);
  await page.goto(choice);
  await thumbnail(page, "Apresentação").click();
  await expect(page.getByRole("group", { name: "Prévia: Apresentação. Só você vê." })).toBeFocused();
  await expect(page.getByRole("heading", { name: "Sobre Ana Exemplo" })).toBeVisible();
  await page.getByRole("button", { name: "Fechar" }).click();
  await expect(thumbnail(page, "Apresentação")).toBeFocused();
  await expect(thumbnail(page, "Vitrine")).toHaveAccessibleName(
    "Vitrine primeiro destaque grande, com imagem na página Contato. No seu site",
  );
  expect(sent).toEqual([]);

  // Off the air: at once.
  await page.keyboard.press("Enter");
  await use(page).click();
  await expect(page.getByText("Modelo trocado.")).toBeVisible();
  await expect(thumbnail(page, "Apresentação")).toHaveAccessibleName(/ No seu site$/);
  await expect(thumbnail(page, "Apresentação")).toBeFocused();
  await page.getByRole("button", { name: "Voltar ao anterior" }).click();
  await expect(thumbnail(page, "Vitrine")).toHaveAccessibleName(/ No seu site$/);
  expect(sent).toEqual([
    { path: "/api/site/look", body: { version: 4, ready: "portrait" } },
    { path: "/api/site/look/undo", body: { version: 5 } },
  ]);
});

test("on the air it asks first", async ({ page, context }) => {
  const { sent } = await openOwnSite(context, { state: "on" });
  await page.goto(choice);
  await thumbnail(page, "Busca primeiro").click();
  await use(page).click();
  const question = page.getByRole("alertdialog", { name: "Usar este modelo agora?" });
  await question.getByRole("button", { name: "Cancelar" }).click();
  await expect(use(page)).toBeFocused();
  expect(sent).toEqual([]);
  await use(page).click();
  await question.getByRole("button", { name: "Usar agora" }).press("Enter");
  await expect(thumbnail(page, "Busca primeiro")).toHaveAccessibleName(/ No seu site$/);
  expect(sent).toHaveLength(1);
});

for (const isPhone of [false, true]) {
  test(`the preview goes on inside itself${isPhone ? ", in the size of a phone" : ""}`, async ({ page, context }) => {
    const documents: string[] = [];
    await openOwnSite(context);
    await page.goto(choice);
    page.on("request", (request) => {
      if (request.resourceType() === "document") documents.push(request.url());
    });
    await thumbnail(page, "Vitrine").click();
    await expect(page.getByRole("group", { name: /^Prévia/ }).getByText("No seu site")).toBeVisible();
    if (isPhone) await page.getByRole("button", { name: "Celular" }).click();
    const site = isPhone ? page.frameLocator("iframe[title='Prévia no celular']") : page;
    if (isPhone) {
      const seen = await site.locator("body").evaluate((body) => ({
        width: body.ownerDocument.defaultView!.innerWidth,
        name: getComputedStyle(body.querySelector("h1")!).fontFamily.split(",")[0],
        margin: getComputedStyle(body).margin,
      }));
      expect(seen).toEqual({ width: 388, name: expect.stringMatching(/display/i), margin: "0px" });
    }

    await site.getByRole("search").getByLabel("Bairro").selectOption("Setor Bueno");
    await site.getByRole("button", { name: "Buscar" }).click();
    await expect(h1(site)).toHaveText("Imóveis à venda");
    await expect(page).toHaveURL(/\/meu-site\/previa\/vitrine\/imoveis\?finalidade=comprar&.*bairro=Setor\+Bueno/);
    await expect(site.getByRole("list", { name: "Filtros em uso" })).toContainText("Bairro: Setor Bueno");
    await site.getByRole("link", { name: /Apartamento de 3 suítes/ }).first().click();
    await expect(h1(site)).toHaveText("Apartamento de 3 suítes com varanda e vista aberta");

    await site.getByRole("link", { name: /^Fachada/ }).first().click();
    await expect(site.getByRole("dialog").getByText("Fachada").first()).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(site.getByRole("dialog", { name: /Fotos/ })).toHaveCount(0);

    await site.getByLabel("Nome").fill("Bia Exemplo");
    await site.getByLabel("WhatsApp com DDD").fill("(62) 99999-0000");
    await site.getByRole("checkbox", { name: /^Autorizo/ }).check();
    await site.getByRole("button", { name: "Enviar" }).click();
    await expect(site.getByText("Prévia: nada foi enviado.")).toBeVisible();

    await site.getByRole("navigation", { name: "Páginas do site" }).getByRole("link", { name: "Sobre" }).click();
    await expect(page).toHaveURL(/\/meu-site\/previa\/vitrine\/sobre$/);
    await expect(h1(site)).toBeInViewport();
    expect(documents).toEqual([]);
    await page.getByRole("button", { name: "Fechar" }).click();
    await expect(thumbnail(page, "Vitrine")).toBeVisible();
  });
}

test("the preview of the site as it is, also opened by its address", async ({ page, context }) => {
  await openOwnSite(context, { look: templates[3].look, look_name: "Bairros" });
  await page.goto("/meu-site/previa/imoveis?finalidade=alugar&bairro=Lugar+Nenhum");
  await expect(page.getByRole("group", { name: "Prévia. Só você vê esta página." })).toBeVisible();
  await expect(h1(page)).toHaveText("Imóveis para alugar");
  await expect(page.getByText("2 imóveis", { exact: true })).toBeVisible();
  await expect(use(page)).toHaveCount(0);
  await page.goto("/meu-site/previa/imoveis/casa-im-9999");
  await expect(h1(page)).toHaveText("Este imóvel não está neste site.");
});

test("who has no site does not find these pages", async ({ page }) => {
  for (const path of [choice, "/meu-site/previa", "/meu-site/previa/bairros"]) {
    await page.goto(path);
    await expect(h1(page)).toHaveText("Página não encontrada");
  }
});

test("only the preview asks for the font of the names in the panel", async ({ page, context }) => {
  const fonts: string[] = [];
  page.on("request", (request) => {
    if (/federo/i.test(request.url())) fonts.push(request.url());
  });
  await openOwnSite(context);
  await page.goto(choice);
  await expect(thumbnail(page, "Vitrine")).toBeVisible();
  await page.evaluate(() => document.fonts.ready.then(() => {}));
  expect(fonts).toEqual([]);
  await thumbnail(page, "Vitrine").click();
  await expect.poll(() => fonts.length).toBeGreaterThan(0);
});

test("the row “Modelo” is closed, says what does not appear, and goes back", async ({ page, context }) => {
  const { sent } = await openOwnSite(context, { has_previous_look: true, look_notices: [{ kind: "few_listings" }, { kind: "no_areas" }] });
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/componentes/modelo-do-site");
  const row = page.getByRole("region", { name: "Modelo" });
  await expect(row).toContainText("Vitrine");
  await expect(row.getByRole("link", { name: "Trocar modelo" })).toHaveCount(0);
  await row.getByRole("button").click();
  await expect(row).toContainText("A busca não aparece: ela começa com 4 imóveis no site.");
  await expect(row.getByRole("link", { name: "Ver perfil" })).toHaveAttribute("href", "/configuracoes/perfil");
  await expect(row.getByRole("link", { name: "Trocar modelo" })).toHaveAttribute("href", choice);
  await expectAccessible(page, 360);
  await row.getByRole("button", { name: "Voltar ao anterior" }).click();
  await expect(page.getByText("Modelo trocado.")).toBeVisible();
  expect(sent).toEqual([{ path: "/api/site/look/undo", body: { version: 4 } }]);
});
