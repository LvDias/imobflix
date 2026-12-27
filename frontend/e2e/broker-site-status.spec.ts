import { answerTo } from "./answer-to";
import { expect, test } from "./test";

const site = "/corretor/ana-exemplo";

for (const [path, status] of Object.entries({
  [site]: 200,
  [`${site}/imoveis/apartamento-im-0042`]: 200,
  [`${site}/imoveis/casa-im-9999`]: 404,
  "/corretor/ninguem": 404,
  "/corretor/ninguem/imoveis/casa-im-0042": 404,
  "/corretor/muitos-acessos": 429,
  "/corretor/fora-do-ar": 503,
})) {
  test(`${path} answers ${status}, out of the search engines`, async ({ request }) => {
    const response = await request.get(path);
    expect(response.status()).toBe(status);
    expect(response.headers()["x-robots-tag"]).toBe("noindex");
    expect(response.headers()["set-cookie"]).toBeUndefined();
  });
}

test("a property that left and a code that never existed have the same answer", async ({ request }) => {
  const [left, never] = [await answerTo(request, `${site}/imoveis/casa-im-9999`), await answerTo(request, `${site}/imoveis/loja-im-0001`)];
  expect(left).toEqual(never);
  expect(left.text).toContain("Este imóvel não está neste site.");
});

test("a closed site and one that never existed have the same answer, without a broker", async ({ request }) => {
  const [closed, never] = [await answerTo(request, "/corretor/fechado"), await answerTo(request, "/corretor/ninguem")];
  expect(closed).toEqual(never);
  expect(closed.text).not.toMatch(/CRECI|Ana Exemplo/);
});

test("a property that is not there keeps the way to the others, with the page open and without JavaScript", async ({ page, browser, baseURL }) => {
  const path = `${site}/imoveis/casa-im-9999`;
  await page.goto(`${site}/imoveis`);
  await page.evaluate((to) => (window as unknown as { next: { router: { push(to: string): void } } }).next.router.push(to), path);
  await expect(page).toHaveURL(path);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Este imóvel não está neste site.");
  await page.getByRole("main").getByRole("link", { name: "Ver imóveis" }).click();
  await expect(page).toHaveURL(`${site}/imoveis`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Imóveis à venda");

  const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
  const plain = await context.newPage();
  await plain.goto(path);
  await expect(plain.getByRole("banner")).toContainText("Ana Exemplo");
  await expect(plain.getByRole("heading", { level: 1 })).toHaveText("Este imóvel não está neste site.");
  await context.close();
});

test("an address of the app that does not exist keeps the page of the app", async ({ request }) => {
  const response = await request.get("/nada");
  expect(response.status()).toBe(404);
  expect(await response.text()).toContain("Página não encontrada");
});
