import AxeBuilder from "@axe-core/playwright";
import type { FrameLocator, Page } from "@playwright/test";
import { noticeTexts } from "../features/broker-site/templates/words";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { openOwnSite, ownId, ownTemplate } from "./site-templates-api";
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

// It is hidden from axe, and always light: on the page of the dark theme its dark ink could not be seen.
async function expectDrawings(page: Page, count: number) {
  const drawings = page.locator(".site[aria-hidden]");
  await expect(drawings).toHaveCount(count);
  const backgrounds = await drawings.evaluateAll((all) => all.map((each) => getComputedStyle(each).backgroundColor));
  expect(backgrounds).not.toContain("rgba(0, 0, 0, 0)");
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
      await expectDrawings(page, 4);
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
    // The photos show some milliseconds before Escape is theirs: until then it closes the preview. Nobody is that fast.
    const preview = page.locator("[role=dialog]", { has: page.locator("#titulo-da-previa") });
    await expect(preview).toHaveCSS("pointer-events", "none");
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => setTimeout(done))));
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

// The links that are not of the router, which the browser would open by itself.
for (const isPhone of [false, true]) {
  test(`a plain link of the site stays in the preview${isPhone ? ", in the size of a phone" : ""}`, async ({ page, context }) => {
    const documents: string[] = [];
    await openOwnSite(context);
    // "Pedir contato" stays in place only on a narrow page.
    if (!isPhone) await page.setViewportSize({ width: 360, height: 800 });
    await page.goto("/meu-site/previa/vitrine/imoveis?pagina=99&quartos=3");
    await expect(h1(page)).toHaveText("Esta página da lista não existe mais.");
    page.on("request", (request) => {
      if (request.resourceType() === "document") documents.push(request.url());
    });
    if (isPhone) await page.getByRole("button", { name: "Celular" }).click();
    const site = isPhone ? page.frameLocator("iframe[title='Prévia no celular']") : page;

    await site.getByRole("link", { name: "Ver a primeira página" }).click();
    await expect(page).toHaveURL(/\/meu-site\/previa\/vitrine\/imoveis\?quartos=3$/);
    await expect(h1(site)).toHaveText("Imóveis à venda");

    const skip = site.getByRole("link", { name: "Pular para o conteúdo" });
    await skip.focus();
    await skip.press("Enter");
    // The page behind keeps its own, empty: the notice of the terms in it is never hidden.
    await expect((isPhone ? site : page.getByRole("dialog")).getByRole("main")).toBeFocused();

    await site.getByRole("link", { name: /Casa de dois andares/ }).click();
    await expect(h1(site)).toHaveText("Casa de dois andares com piscina e quatro suítes");
    await site.getByRole("link", { name: "Pedir contato", exact: true }).click();
    const form = site.getByRole("region", { name: "Gostou deste imóvel?" });
    await expect(form).toBeFocused();
    await expect(form).toBeInViewport();
    await expect(page).toHaveURL(/im-0057$/);
    expect(documents).toEqual([]);
  });
}

test("changed in another tab: the preview says it, reads again and then changes", async ({ page, context }) => {
  const own = await openOwnSite(context);
  await context.route(
    "**/api/site/look",
    (route) => {
      own.change({});
      return route.fallback();
    },
    { times: 1 },
  );
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto(choice);
  await thumbnail(page, "Apresentação").click();
  await use(page).click();
  const bar = page.getByRole("group", { name: /^Prévia/ });
  await expect(bar.getByRole("alert")).toContainText("O modelo que você está vendo continua escolhido.");
  await expectAccessible(page, 360);
  await bar.getByRole("button", { name: "Recarregar" }).click();
  await expect(bar.getByRole("alert")).toHaveCount(0);
  await expect(bar).toBeFocused();
  await use(page).click();
  await expect(page.getByText("Modelo trocado.")).toBeVisible();
  expect(own.sent.map(({ body }) => body)).toEqual([
    { version: 4, ready: "portrait" },
    { version: 5, ready: "portrait" },
  ]);
});

test("without an answer the preview says that it does not know, and the choice shows what the site has", async ({ page, context }) => {
  const own = await openOwnSite(context);
  await context.route(
    "**/api/site/look",
    (route) => {
      own.change({ look: templates[1].look, look_name: templates[1].name, has_previous_look: true });
      return route.abort();
    },
    { times: 1 },
  );
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto(choice);
  await thumbnail(page, "Apresentação").click();
  await use(page).click();
  const bar = page.getByRole("group", { name: /^Prévia/ });
  await expect(bar.getByRole("alert")).toContainText("Não deu para confirmar se o modelo foi trocado. Confira antes de repetir.");
  await expectAccessible(page, 360);
  await expect(page.getByText("Modelo trocado.")).toHaveCount(0);
  await bar.getByRole("button", { name: "Fechar" }).click();
  await expect(thumbnail(page, "Apresentação")).toHaveAccessibleName(/ No seu site$/);
});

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
  const { sent } = await openOwnSite(context, { has_previous_look: true, look_notices: [{ kind: "few_listings", code: null }, { kind: "no_areas", code: null }] });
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

const everyNotice = (Object.keys(noticeTexts) as (keyof typeof noticeTexts)[]).map((kind) => ({ kind, code: kind.endsWith("_left") ? "IM-0042" : null }));

async function openRowWithEveryNotice(page: Page) {
  await page.goto("/componentes/modelo-do-site");
  const row = page.getByRole("region", { name: "Modelo" });
  await row.getByRole("button").click();
  await expect(row.getByRole("listitem")).toHaveCount(everyNotice.length);
}

for (const colorScheme of ["light", "dark"] as const) {
  for (const width of [360, 1280]) {
    test(`the open row “Modelo” with every notice is accessible at ${width}, ${colorScheme}`, async ({ page, context }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await openOwnSite(context, { has_previous_look: true, look_notices: everyNotice });
      await openRowWithEveryNotice(page);
      await expectDrawings(page, 1);
      await expectAccessible(page, width);
    });
  }
}

test("the open row “Modelo” with every notice loses nothing with large text", async ({ page, context }) => {
  await largeText(page);
  await openOwnSite(context, { has_previous_look: true, look_notices: everyNotice });
  await openRowWithEveryNotice(page);
  await expectNothingLost(page);
});

const sheet = (page: Page) => page.getByRole("dialog").first();
const step = (page: Page, name: string) => sheet(page).getByRole("heading", { name });
const next = (page: Page) => sheet(page).getByRole("button", { name: "Continuar" }).click();
const own = [ownTemplate(0), ownTemplate(1, { name: "Apartamentos no centro", accent: "red" })];

test("“Criar modelo” one step at a time, with the preview of what is not saved, and then in the site", async ({ page, context }) => {
  const { sent } = await openOwnSite(context);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto(choice);
  await expect(page.getByText("Você ainda não criou um modelo.")).toBeVisible();
  await page.getByRole("button", { name: "Criar modelo" }).click();
  await expect(step(page, "De onde começar?")).toBeVisible();
  await expectAccessible(page, 360);
  await sheet(page).getByRole("radio", { name: "Apresentação" }).check();
  await next(page);

  await expect(step(page, "O que aparece?")).toBeFocused();
  await expectAccessible(page, 360);
  await sheet(page).getByRole("checkbox", { name: "Onde atende" }).uncheck();
  await next(page);

  await expect(step(page, "Em que ordem?")).toBeFocused();
  await expectAccessible(page, 360);
  await expect(sheet(page).getByRole("button", { name: "Subir Sobre você" })).toHaveCount(0);
  await expect(sheet(page).getByRole("button", { name: "Descer Contato" })).toHaveCount(0);
  await sheet(page).getByRole("button", { name: "Subir Destaques" }).press("Enter");
  // Now it is the first one.
  await expect(sheet(page).getByRole("button", { name: "Descer Destaques" })).toBeFocused();
  await expect(sheet(page).getByText("Destaques, 2 de 4")).toBeAttached();
  await next(page);

  await expect(step(page, "Tamanho dos destaques")).toBeFocused();
  await expectAccessible(page, 360);
  await sheet(page).getByRole("radio", { name: "Em lista" }).check();
  await next(page);

  await expect(step(page, "Cor e imagens")).toBeFocused();
  await sheet(page).getByRole("radio", { name: "Vermelho" }).check();
  const opening = sheet(page).getByRole("radiogroup", { name: "Imagem da abertura" });
  await expect(opening.getByRole("radio", { name: "Capa do primeiro destaque" })).toHaveCount(0);
  await sheet(page).getByRole("radiogroup", { name: "Imagem da página Contato" }).getByRole("radio", { name: "Escolher de um imóvel" }).check();
  await next(page);
  await expect(sheet(page).getByText("Escolha uma foto.")).toBeVisible();
  await sheet(page).getByRole("button", { name: /Apartamento de 3 suítes/ }).click();
  await sheet(page).getByRole("button", { name: "Sala" }).click();
  await expect(sheet(page).getByRole("img", { name: "Foto escolhida" })).toBeVisible();
  await expect(sheet(page).getByText("Escolha uma foto.")).toHaveCount(0);
  await expectAccessible(page, 360);

  // The links go on inside, and closing gives back every choice.
  await sheet(page).getByRole("button", { name: "Ver prévia" }).click();
  const bar = page.getByRole("group", { name: "Prévia. Só você vê esta página." });
  await expect(bar).toBeFocused();
  await expect(use(page)).toHaveCount(0);
  await page.getByRole("navigation", { name: "Páginas do site" }).getByRole("link", { name: "Contato" }).click();
  await expect(h1(page)).toContainText("Ana Exemplo");
  await expect(page).toHaveURL(/\/meu-site\/modelos\?novo=1$/);
  await expectAccessible(page, 360);
  await bar.getByRole("button", { name: "Fechar" }).click();
  await expect(sheet(page).getByRole("button", { name: "Ver prévia" })).toBeFocused();
  await next(page);

  await expect(step(page, "Nome do modelo")).toBeFocused();
  await sheet(page).getByLabel("Nome").fill("Casas de campo");
  await expectAccessible(page, 360);
  expect(sent).toEqual([]);
  await sheet(page).getByRole("button", { name: "Salvar modelo" }).click();
  await expect(step(page, "Modelo salvo.")).toBeFocused();
  await expectAccessible(page, 360);
  const look = {
    opening: templates[1].look.opening,
    home: [{ block: "highlights", size: "list", up_to: 3 }, { block: "about" }, { block: "contact" }],
    contact_page: { picture: { source: "photo", key: "IM-0042-1" } },
  };
  expect(sent).toEqual([{ path: "/api/site/templates", body: { name: "Casas de campo", accent: "red", look } }]);
  await use(page).click();
  await expect(page.getByText("Modelo trocado.")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(thumbnail(page, "Casas de campo")).toHaveAccessibleName(/ No seu site$/);
  expect(sent.at(-1)).toEqual({ path: "/api/site/look", body: { version: 4, template_id: ownId(0) } });
});

for (const colorScheme of ["light", "dark"] as const) {
  for (const width of [320, 360, 768, 1280]) {
    test(`the own templates and the list of their steps are accessible at ${width}, ${colorScheme}`, async ({ page, context }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await openOwnSite(context, {}, own);
      await page.goto(choice);
      await page.getByRole("button", { name: "Mais ações Casas de campo" }).click();
      await expectAccessible(page, width);
      await expectDrawings(page, 6);
      await page.getByRole("button", { name: "Editar Casas de campo" }).click();
      await expectAccessible(page, width);
      for (const title of ["O que aparece?", "Em que ordem?", "Tamanho dos destaques", "Cor e imagens", "Nome do modelo"]) {
        await sheet(page).getByRole("button", { name: new RegExp(`^${title.replace("?", "\\?")}`) }).click();
      }
      await expectAccessible(page, width);
    });
  }
}

test("the own templates and their steps lose nothing with large text", async ({ page, context }) => {
  await largeText(page);
  await openOwnSite(context, {}, own);
  await page.goto(choice);
  await page.getByRole("button", { name: "Mais ações Apartamentos no centro" }).click();
  await expectNothingLost(page);
  await page.getByRole("button", { name: "Criar modelo" }).click();
  const forward = sheet(page).getByRole("button", { name: "Continuar" });
  for (const title of ["De onde começar?", "O que aparece?", "Em que ordem?", "Tamanho dos destaques", "Cor e imagens"]) {
    await expect(step(page, title)).toBeVisible();
    await expectNothingLost(page, forward);
    await forward.click();
  }
  await expect(step(page, "Nome do modelo")).toBeVisible();
  await expectNothingLost(page, sheet(page).getByRole("button", { name: "Salvar modelo" }));
});

test("leaving with something changed asks first, and without it closes", async ({ page, context }) => {
  await openOwnSite(context, {}, own);
  await page.goto(choice);
  await page.getByRole("button", { name: "Mais ações Casas de campo" }).click();
  const edit = page.getByRole("button", { name: "Editar Casas de campo" });
  await edit.click();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(edit).toBeFocused();
  await edit.click();
  await sheet(page).getByRole("button", { name: /^O que aparece\?/ }).click();
  await sheet(page).getByRole("checkbox", { name: "Busca" }).check();
  await page.keyboard.press("Escape");
  const question = page.getByRole("alertdialog", { name: "Descartar o que você mudou?" });
  await question.getByRole("button", { name: "Descartar" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("the site keeps the version it has until “Atualizar o site”, and also after the template is deleted", async ({ page, context }) => {
  const used = { look: own[0].look, look_name: own[0].name, own_template_state: "current", accent: "blue" } as const;
  const { sent } = await openOwnSite(context, used, own);
  await page.goto(choice);
  await page.getByRole("button", { name: "Mais ações Casas de campo" }).click();
  await page.getByRole("button", { name: "Editar Casas de campo" }).click();
  await sheet(page).getByRole("button", { name: /^Cor e imagens/ }).click();
  await sheet(page).getByRole("radio", { name: "Roxo" }).check();
  await sheet(page).getByRole("button", { name: "Salvar modelo" }).click();
  await sheet(page).getByRole("button", { name: "Agora não" }).click();
  await expect(page.getByText("Seu site usa a versão anterior deste modelo.")).toBeVisible();
  await page.getByRole("button", { name: "Atualizar o site" }).click();
  await expect(page.getByText("Seu site usa a versão anterior deste modelo.")).toHaveCount(0);
  await expect(thumbnail(page, "Casas de campo")).toBeFocused();
  expect(sent.map(({ path }) => path)).toEqual([`/api/site/templates/${ownId(0)}`, "/api/site/look"]);

  await page.getByRole("button", { name: "Apagar Casas de campo" }).click();
  const question = page.getByRole("alertdialog", { name: "Apagar o modelo Casas de campo?" });
  await expect(question).toContainText("O seu site continua como está. Não dá para desfazer.");
  await question.getByRole("button", { name: "Apagar" }).click();
  await expect(page.getByText("Modelo apagado.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Seus modelos" })).toBeFocused();
  await expect(thumbnail(page, "Casas de campo")).toHaveCount(0);

  await page.goto("/componentes/modelo-do-site");
  const row = page.getByRole("region", { name: "Modelo" });
  await row.getByRole("button").click();
  await expect(row).toContainText("Modelo próprio, já apagado da lista");
  await row.getByRole("link", { name: "Salvar como modelo" }).click();
  await expect(page.getByRole("dialog", { name: "Salvar como modelo" })).toBeVisible();
});

test("a chosen photo that left says so where it was chosen", async ({ page, context }) => {
  const look = { ...own[0].look, contact_page: { picture: { source: "photo", key: "IM-0042-1" } as const } };
  await openOwnSite(context, {}, [ownTemplate(0, { look })]);
  await context.route("**/api/site/preview/photos/**", (route) => route.fulfill({ status: 404 }));
  await page.goto(`${choice}?editar=${ownId(0)}`);
  await sheet(page).getByRole("button", { name: /^Cor e imagens/ }).click();
  await expect(sheet(page).getByText("Esta foto saiu do site. Escolha outra.")).toBeVisible();
});
