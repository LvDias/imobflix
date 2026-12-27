import AxeBuilder from "@axe-core/playwright";
import type { BrowserContext, Page } from "@playwright/test";
import { expectNothingLost, largeText } from "./large-text";
import { expect, test } from "./test";

const site = "/corretor/ana-exemplo";
const property = `${site}/imoveis/apartamento-im-0042`;
const pages = ["", "/imoveis", "/imoveis/apartamento-im-0042", "/sobre", "/contato"];
const accents = ["black", "gray", "red", "orange", "mustard", "green", "blue", "purple", "pink"];

const drawing = (color: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 3"><rect width="4" height="3" fill="${color}"/></svg>`;

test.beforeEach(({ context }) =>
  context.route(/\/api\/public\/site-(photos|portraits)\//, (route) =>
    route.fulfill({ contentType: "image/svg+xml", body: drawing("#9db4a0") }),
  ),
);

const h1 = (page: Page) => page.getByRole("heading", { level: 1 });

// The site is light for everyone, so the check of the app, which looks at the theme, is not for it.
async function expectAccessible(page: Page) {
  await page.evaluate(() => document.fonts.ready.then(() => {}));
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(violations).toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
}

async function requestsOf(context: BrowserContext) {
  const asked: { url: URL; cookie?: string }[] = [];
  context.on("request", (request) => {
    if (request.url().startsWith("http")) asked.push({ url: new URL(request.url()), cookie: request.headers().cookie });
  });
  return asked;
}

for (const path of pages) {
  const name = path || "/";
  for (const width of [360, 1280]) {
    test(`${name} is accessible at ${width}, light also in dark mode, and asks no other host`, async ({ page, context, baseURL }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme: "dark" });
      const asked = await requestsOf(context);
      await page.goto(`${site}${path}`);
      await expect(h1(page)).toBeVisible();
      await expectAccessible(page);
      expect(
        await page.evaluate(() => {
          const look = getComputedStyle(document.querySelector(".site")!);
          return [look.backgroundColor, look.colorScheme];
        }),
      ).toEqual([expect.stringMatching(/^(rgb\(255, 255, 255\)|lab\(100\b|oklch\(1 )/), "light"]);
      expect(new Set(asked.map(({ url }) => url.origin))).toEqual(new Set([baseURL]));
      // Whoever visits has no account: nothing of the app is asked.
      expect(asked.map(({ url }) => url.pathname).filter((each) => each.startsWith("/api/") && !each.startsWith("/api/public/"))).toEqual([]);
    });
  }

  test(`${name} loses nothing at 320 px with large text`, async ({ page }) => {
    await largeText(page);
    await page.goto(`${site}${path}`);
    await expect(h1(page)).toBeVisible();
    await expectNothingLost(page);
  });

  test(`${name} says who the broker is, without JavaScript`, async ({ browser, baseURL }) => {
    const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
    const page = await context.newPage();
    await page.goto(`${site}${path}`);
    await expect(h1(page)).toBeVisible();
    await expect(page.getByRole("banner")).toContainText("Corretor(a) de imóveis · CRECI-GO 00000");
    await expect(page.getByRole("main")).toBeVisible();
    await context.close();
  });
}

for (const accent of accents) {
  test(`the colour ${accent} has contrast in the home and in a property`, async ({ page }) => {
    for (const path of ["", "/imoveis/casa-im-0070"]) {
      await page.goto(`/corretor/cor-${accent}${path}`);
      await expect(h1(page)).toBeVisible();
      await expectAccessible(page);
    }
  });
}

test("the menu marks the page of now", async ({ page }) => {
  await page.goto(`${site}/imoveis`);
  const menu = page.getByRole("navigation", { name: "Páginas do site" });
  const item = menu.getByRole("link", { name: "Imóveis" });
  await expect(item).toHaveAttribute("aria-current", "page");
  const color = (link: typeof item) => link.evaluate((element) => getComputedStyle(element).borderBottomColor);
  expect(await color(item)).not.toBe(await color(menu.getByRole("link", { name: "Sobre" })));
});

test("the home searches the list, and the label of the price follows what is wanted", async ({ page }) => {
  await page.goto(site);
  const search = page.getByRole("search", { name: "Buscar imóveis" });
  await expect(search.getByRole("textbox", { name: "Preço até" })).toBeVisible();
  await search.getByText("Alugar", { exact: true }).click();
  await search.getByRole("textbox", { name: "Aluguel até, por mês" }).fill("4.000");
  await search.getByRole("button", { name: "Buscar" }).click();
  await expect(h1(page)).toHaveText("Imóveis para alugar");
  await expect(page).toHaveURL(/finalidade=alugar.*preco-ate=4\.000/);
  await expect(page.getByRole("main").getByText("1 imóvel", { exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: /IM-0102/ })).toBeVisible();
});

test("the list keeps the filters in the address, takes each one off and goes to the next page", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`${site}/imoveis`);
  const filters = page.getByRole("form", { name: "Filtros" });
  await filters.getByLabel("Tipo").selectOption("Casa (10)");
  await filters.getByLabel("Preço até").fill("600.000");
  await filters.getByRole("button", { name: "Ver imóveis" }).click();
  const used = page.getByRole("list", { name: "Filtros em uso" });
  await expect(used.getByRole("link", { name: "Tirar o filtro Tipo: Casa" })).toBeVisible();
  await expect(page.getByText("6 imóveis", { exact: true })).toBeVisible();
  await used.getByRole("link", { name: /Até R\$/ }).click();
  await expect(page.getByText("10 imóveis", { exact: true })).toBeVisible();
  await expect(filters.getByLabel("Preço até")).toHaveValue("");
  await used.getByRole("link", { name: "Limpar filtros" }).click();
  await expect(used).toBeHidden();
  await page.getByRole("link", { name: "Próxima" }).click();
  await expect(page.getByRole("navigation", { name: "Páginas", exact: true })).toContainText("Página 2 de 2");
});

test("the list says what is wrong with the prices", async ({ page }) => {
  await page.goto(`${site}/imoveis?preco-de=900000&preco-ate=100000`);
  await expect(page.getByRole("main").getByRole("alert")).toHaveText("O preço inicial é maior que o final. Troque os valores.");
  await expect(page.getByLabel("Preço de")).toHaveAttribute("aria-invalid", "true");
  await expectAccessible(page);
  await page.goto(`${site}/imoveis?preco-ate=100`);
  await expect(page.getByRole("heading", { name: "Nenhum imóvel com estes filtros." })).toBeVisible();
});

test("on a phone the filters open with a button, also without JavaScript", async ({ browser, baseURL }) => {
  const context = await browser.newContext({ javaScriptEnabled: false, baseURL, viewport: { width: 360, height: 800 } });
  const page = await context.newPage();
  await page.goto(`${site}/imoveis?quartos=3`);
  await expect(page.getByLabel("Tipo")).toBeHidden();
  await page.getByText("Filtrar (1)").click();
  await expect(page.getByLabel("Quartos")).toHaveValue("3");
  await context.close();
});

test("the button of the bar is beside one price, and under two or a long one", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 780 });
  const bar = page.getByRole("link", { name: "Pedir contato" }).filter({ visible: true });
  for (const [path, isBeside] of [
    [`${site}/imoveis/x-im-0057`, true],
    [`${site}/imoveis/x-im-0102`, true],
    [property, false],
    ["/corretor/precos-longos/imoveis/fazenda-im-0302", false],
  ] as const) {
    await page.goto(path);
    await expect(bar).toBeInViewport({ ratio: 1 });
    const button = await bar.boundingBox();
    const price = await page.locator(".site-amount").filter({ visible: true }).last().boundingBox();
    expect(button!.y < price!.y + price!.height, path).toBe(isBeside);
  }
});

test("an amount has cents only when there are any", async ({ page }) => {
  await page.goto(property);
  await expect(page.locator(".site-amount").filter({ visible: true }).first()).toHaveText("R$ 890.000");
  await expect(page.getByText("R$ 780 por mês")).toBeVisible();
  await expect(page.getByText("R$ 2.350,50 por ano")).toBeVisible();
  await expect(page.getByText(/,00\b/)).toHaveCount(0);
  await page.goto("/corretor/precos-longos/imoveis/fazenda-im-0302");
  await expect(page.locator(".site-amount").filter({ visible: true }).first()).toHaveText("R$ 18.890.350,55");
});

test("each price is whole and in one line on the narrowest phone, with the text of the phone doubled", async ({ page }) => {
  const least = { "/imoveis": 26, "/imoveis?finalidade=alugar": 26, "/imoveis/casa-im-0301": 32, "/imoveis/fazenda-im-0302": 32, "/imoveis/casa-im-0304": 32 };
  const measure = () =>
    page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>(".site-amount")]
        .filter((amount) => amount.checkVisibility())
        .map((amount) => {
          const text = amount.firstElementChild as HTMLElement;
          return {
            size: parseFloat(getComputedStyle(text).fontSize),
            isWhole: text.getBoundingClientRect().right <= document.documentElement.clientWidth && text.getClientRects().length === 1,
            fits: text.getBoundingClientRect().width <= amount.getBoundingClientRect().width + 0.5,
          };
        }),
    );
  const check = async () => {
    for (const [path, size] of Object.entries(least)) {
      await page.goto(`/corretor/precos-longos${path}`);
      await expect(h1(page)).toBeVisible();
      await page.evaluate(() => document.fonts.ready.then(() => {}));
      const amounts = await measure();
      expect(amounts.length, path).toBeGreaterThan(0);
      for (const amount of amounts) expect(amount, path).toEqual({ size: expect.any(Number), isWhole: true, fits: true });
      expect(Math.min(...amounts.map((amount) => amount.size)), path).toBeGreaterThanOrEqual(path.includes("im-0") ? 22 : size);
      if (path.includes("im-0")) expect(Math.max(...amounts.map((amount) => amount.size)), path).toBeGreaterThanOrEqual(size);
    }
  };
  await page.setViewportSize({ width: 320, height: 800 });
  await check();
  await largeText(page);
  await check();
});

test("without the font of the names, everything is in the font of the app and nothing leaves the screen", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  await page.route(/\.woff2$/, (route) => route.abort());
  if (page.context().browser()?.browserType().name() === "chromium") await largeText(page);
  for (const path of ["", "/imoveis/casa-im-0304"]) {
    await page.goto(`/corretor/precos-longos${path}`);
    await expect(h1(page)).toBeVisible();
    await expect(page.locator(".site-amount").first()).toContainText("R$");
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  }
});

test("only the site asks for the font of the names", async ({ page, request }) => {
  const fontOf = async (path: string) => {
    const html = await (await request.get(path)).text();
    if (/federo[^"]*\.woff2/i.test(html)) return true;
    const styles = [...html.matchAll(/href="([^"]+\.css[^"]*)"/g)].map(([, href]) => href);
    const sheets = await Promise.all(styles.map(async (href) => (await request.get(href)).text()));
    return sheets.some((sheet) => /federo/i.test(sheet));
  };
  expect(await fontOf(site)).toBe(true);
  for (const path of ["/entrar", "/termos", "/"]) expect(await fontOf(path), path).toBe(false);
  await page.goto(site);
  await page.evaluate(() => document.fonts.ready.then(() => {}));
  expect(await page.evaluate(() => [...document.fonts].some(({ family, status }) => /siteDisplayFont/.test(family) && status === "loaded"))).toBe(true);
});

test("the photos open, change by key and by touch, and close where they were opened", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await page.goto(property);
  const open = page.getByRole("link", { name: "Ver as 6 fotos" });
  await open.click();
  const photos = page.getByRole("dialog", { name: /^Fotos de/ });
  await expect(photos.getByText("Foto 1 de 6")).toBeVisible();
  await expectAccessible(page);
  await page.keyboard.press("ArrowLeft");
  await expect(photos.getByText("Foto 6 de 6")).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(photos.getByText("Foto 1 de 6")).toBeVisible();
  await page.keyboard.press("ArrowLeft");
  await expect(photos.getByText("Foto 6 de 6")).toBeVisible();
  await photos.getByRole("button", { name: "Próxima" }).click();
  await expect(photos.getByText("Foto 1 de 6")).toBeVisible();
  await page.mouse.move(300, 350);
  await page.mouse.down();
  await page.mouse.move(80, 350, { steps: 5 });
  await page.mouse.up();
  await expect(photos.getByText("Foto 2 de 6")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(photos).toBeHidden();
  await expect(open).toBeFocused();
});

test("without JavaScript the photos and the reason of the form are in the page", async ({ browser, baseURL }) => {
  const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
  const page = await context.newPage();
  await page.goto(property);
  await expect(page.locator("#fotos img")).toHaveCount(6);
  // By its element: Playwright does not look for a text inside a `noscript`.
  await expect(page.locator("form noscript p")).toHaveText("Para enviar por aqui, ligue o JavaScript do navegador.");
  await expect(page.locator("form noscript p")).toBeVisible();
  await expect(page.getByRole("button", { name: "Enviar" })).toBeDisabled();
  await expect(page.getByRole("link", { name: /^Conversar no WhatsApp/ })).toBeVisible();
  await context.close();
});

test("the bar of the phone leaves when the form is on the screen, and never covers what has the focus", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await page.goto(property);
  const ask = page.getByRole("link", { name: "Pedir contato" });
  await expect(ask).toBeInViewport();
  await ask.click();
  await expect(page.getByRole("textbox", { name: "Nome" })).toBeInViewport();
  await expect(ask).toBeHidden();

  // Leaving the form by the keyboard, the bar comes back under what has the focus.
  await page.getByRole("button", { name: "Enviar" }).focus();
  const last = page.getByRole("contentinfo").getByRole("link", { name: "Como o Imobflix trata os dados" });
  for (let tabs = 0; tabs < 12 && !(await last.evaluate((link) => link === document.activeElement)); tabs++) {
    await page.keyboard.press("Tab");
    await page.waitForTimeout(150);
    const place = await page.evaluate(() => {
      const { top, bottom } = document.activeElement!.getBoundingClientRect();
      return { name: document.activeElement!.textContent, isInSight: top >= 0 && bottom <= window.innerHeight };
    });
    expect(place).toEqual({ name: place.name, isInSight: true });
  }
  await expect(last).toBeFocused();
  await expect(ask).toBeVisible();
});

test("the request for contact goes without a cookie and with the property", async ({ page, context, baseURL }) => {
  await context.addCookies([{ name: "sessao-de-teste", value: "x", url: baseURL! }]);
  let sent: { body: unknown; cookie?: string } | undefined;
  await page.route("**/api/public/sites/ana-exemplo/leads", async (route) => {
    sent = { body: route.request().postDataJSON(), cookie: (await route.request().allHeaders()).cookie };
    await route.fulfill({ status: 202 });
  });
  await page.goto(`${property}?preco-ate=1`);
  await page.getByRole("textbox", { name: "Nome" }).fill("Bia Exemplo");
  await page.getByRole("textbox", { name: "WhatsApp com DDD" }).fill("(62) 99999-0000");
  await page.getByRole("checkbox", { name: /^Autorizo/ }).check();
  await page.getByRole("button", { name: "Enviar" }).click();
  await expect(page.getByRole("heading", { name: "Recebemos seus dados." })).toBeFocused();
  await expectAccessible(page);
  expect(sent?.cookie).toBeUndefined();
  expect(sent?.body).toMatchObject({ property_code: "IM-0042", property_purpose: "sale", consent: true, page_url: `${baseURL}${property}` });
});

test("a site without properties, without the form or of a company says so", async ({ page }) => {
  await page.goto("/corretor/sem-imovel");
  await expect(page.getByRole("heading", { name: "Novos imóveis em breve." })).toBeVisible();
  await expect(page.getByRole("main").getByRole("link", { name: "Ver imóveis" })).toHaveCount(0);
  await expect(page.getByRole("search")).toHaveCount(0);
  await expectAccessible(page);
  await page.goto("/corretor/so-whatsapp");
  await expect(page.getByRole("link", { name: "Pedir contato" })).toHaveCount(0);
  await expect(page.getByRole("main").getByRole("link", { name: /^Conversar no WhatsApp/ })).toHaveAttribute("href", /^https:\/\/wa\.me\/5562/);
  await page.goto("/corretor/empresa");
  await expect(page.getByRole("banner")).toContainText("CRECI-GO 00000-J");
  await expect(page.getByRole("banner")).not.toContainText("Corretor");
});

test("the end of the first page and the contact offer only the ways there are", async ({ page }) => {
  const conversation = page.getByRole("main").getByRole("link", { name: /^Conversar no WhatsApp/ });
  const ask = page.getByRole("main").getByRole("link", { name: "Pedir contato" });
  await page.goto(site);
  await expect(ask).toHaveCount(1);
  await expect(conversation).toHaveAttribute("href", /^https:\/\/wa\.me\/5562/);
  await page.goto(`${site}/contato`);
  await expect(page.getByText("Preencha o formulário ou chame no WhatsApp.", { exact: true })).toBeVisible();
  await page.goto("/corretor/sem-whatsapp");
  await expect(ask).toHaveCount(1);
  await expect(conversation).toHaveCount(0);
  await page.goto("/corretor/sem-whatsapp/contato");
  await expect(page.getByText("Preencha o formulário.", { exact: true })).toBeVisible();
  await expect(conversation).toHaveCount(0);
});

test("without the photo of the broker their initials are in its place", async ({ page }) => {
  await page.route("**/api/public/site-portraits/**", (route) => route.fulfill({ status: 404 }));
  await page.goto(`${site}/contato`);
  await expect(page.getByRole("banner").getByText("AE", { exact: true })).toBeVisible();
});

test("what is not there says so, without saying why", async ({ page }) => {
  await page.goto("/corretor/ninguem");
  await expect(h1(page)).toHaveText("Esta página não está disponível.");
  await expect(page.locator('meta[name="robots"]').first()).toHaveAttribute("content", /noindex/);
  await expectAccessible(page);
  await page.goto("/corretor/fora-do-ar");
  await expect(h1(page)).toHaveText("O site está fora do ar por alguns minutos.");
  await page.goto("/corretor/muitos-acessos/imoveis");
  await expect(h1(page)).toHaveText("Muitos acessos em pouco tempo.");
  await page.goto(`${site}/imoveis/casa-im-9999`);
  await expect(h1(page)).toBeVisible();
  await expect(page.getByRole("banner")).toContainText("Ana Exemplo");
  await expectAccessible(page);
  await page.goto(`${site}/imoveis?pagina=99&quartos=3`);
  await expect(h1(page)).toHaveText("Esta página da lista não existe mais.");
  await page.getByRole("link", { name: "Ver a primeira página" }).click();
  await expect(page).toHaveURL(`${site}/imoveis?quartos=3`);
});

test("each page has its title and its own address for the search engines", async ({ page }) => {
  const canonical = () => page.locator('link[rel="canonical"]').first().getAttribute("href");
  const expected = {
    "": "Ana Exemplo, corretor(a) de imóveis em Goiânia",
    "/imoveis": "Imóveis à venda em Goiânia · Ana Exemplo",
    "/imoveis/apartamento-im-0042": "Apartamento de 3 suítes com varanda e vista aberta · Ana Exemplo",
    "/sobre": "Sobre Ana Exemplo",
    "/contato": "Falar com Ana Exemplo",
  };
  for (const [path, title] of Object.entries(expected)) {
    await page.goto(`${site}${path}`);
    await expect(page).toHaveTitle(title);
    expect(await canonical(), path).toContain(path.includes("im-0042") ? `${site}/imoveis/apartamento-de-3-suites` : `${site}${path}`);
  }
  await page.goto(`${site}/imoveis?quartos=3`);
  await expect(page).toHaveTitle(/^\d+ imóveis à venda · Ana Exemplo$/);
  await expect(page.locator('meta[name="robots"]').first()).toHaveAttribute("content", /noindex/);
});
