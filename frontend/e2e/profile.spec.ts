import type { Page, Route } from "@playwright/test";
import type { Profile } from "../features/profile/api/use-profile";
import { newProfile, savedProfile } from "../features/profile/components/test-support";
import { brandName } from "../lib/brand";
import { expectAccessible } from "./axe";
import { expectInReach } from "./large-text";
import { expect, owner, test } from "./test";
import { isUncovered } from "./uncovered";

const pixel = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
  "base64",
);
const bucket = "https://bucket.exemplo.com";
const slugs = ["identificacao", "creci", "contato", "atuacao", "apresentacao", "dados-bancarios"];

async function mockProfile(page: Page, profile: Profile) {
  const api = { profile, saves: [] as { path: string; body: unknown }[], reveals: [] as string[] };
  await page.route("**/api/profile", (route) => route.fulfill({ json: { data: api.profile } }));
  await page.route(/\/api\/profile\/[a-z-]+$/, (route) => {
    api.saves.push({ path: new URL(route.request().url()).pathname, body: route.request().postDataJSON() });
    return route.fulfill({ json: { data: api.profile } });
  });
  await page.route("**/api/profile/reveals", (route) => {
    const { field } = route.request().postDataJSON();
    api.reveals.push(field);
    const value = field === "creci_card" ? `${bucket}/carteira?${api.reveals.length}` : "52998224725";
    return route.fulfill({ json: { data: { value } } });
  });
  await page.route(`${bucket}/**`, (route) => route.fulfill({ contentType: "image/png", body: pixel }));
  return api;
}

const stepHeading = (page: Page, name: string) => page.getByRole("heading", { level: 2, name });
const withPhoto = (url: string | null): Profile => ({
  ...savedProfile,
  public: { ...savedProfile.public, photo_url: url },
});

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`profile steps have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      const api = await mockProfile(page, savedProfile);
      for (const slug of slugs) {
        await page.goto(`/configuracoes/perfil?etapa=${slug}`);
        await expect(page.getByRole("button", { name: /^Salvar e/ })).toBeVisible();
        await expectAccessible(page, width);
      }
      api.profile = newProfile;
      await page.goto("/configuracoes/perfil?etapa=dados-bancarios");
      await page.getByLabel("Tipo de chave Pix").selectOption("CPF");
      await page.getByLabel("Chave Pix", { exact: true }).fill("111");
      await page.getByRole("button", { name: "Salvar e concluir" }).click();
      await expect(page.getByText("CPF inválido. Confira os números.")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`profile dialogs, lists and errors have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await mockProfile(page, newProfile);
      await page.goto("/configuracoes/perfil");
      await expect(page).toHaveTitle(`Perfil · ${brandName}`);
      await page.getByRole("button", { name: /^Faltam 4 itens no seu perfil/ }).click();
      await expect(page.getByRole("link", { name: "Área de atuação" })).toBeVisible();
      if (width === 360) await page.getByRole("button", { name: "Ver etapas" }).click();
      await expect(page.getByRole("navigation", { name: "Etapas do perfil" })).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Alterar CPF" }).click();
      await page.getByRole("link", { name: "Fazer depois" }).click();
      await expect(page.getByRole("alertdialog", { name: "Sair sem salvar?" })).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Continuar editando" }).click();

      await page.route("**/api/profile/identification", (route) =>
        route.fulfill({ status: 409, json: { error: { code: "conflict", field: null, message: "Conflito" } } }),
      );
      await page.getByRole("button", { name: "Salvar e continuar" }).click();
      await expect(page.getByRole("button", { name: "Recarregar" })).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Cancelar" }).click();
      await page.route("**/api/profile", (route) => route.fulfill({ status: 500, json: {} }));
      await page.goto("/configuracoes/perfil");
      await expect(page.getByText("Não foi possível carregar seu perfil.")).toBeVisible({ timeout: 15_000 });
      await expectAccessible(page, width);
    });
  }
}

test("Configurações says what is missing and leads to the profile, step by step, by keyboard", async ({ page }) => {
  const api = await mockProfile(page, newProfile);
  await page.goto("/configuracoes");
  await page.getByRole("link", { name: /Faltam 4 itens no seu perfil\./ }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: "Perfil" })).toBeFocused();
  await expect(page).toHaveURL("/configuracoes/perfil?etapa=identificacao");

  await page.getByRole("button", { name: /^Faltam 4 itens no seu perfil/ }).press("Enter");
  await page.getByRole("link", { name: "Área de atuação" }).focus();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/configuracoes/perfil?etapa=atuacao");
  const cities = page.getByRole("combobox", { name: "Cidades" });
  await expect(cities).toBeFocused();
  await page.keyboard.type("Campinas");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("list", { name: "Cidades" }).getByText("Campinas", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Alto padrão" }).press("Enter");
  await expect(page.getByRole("button", { name: "Alto padrão" })).toHaveAttribute("aria-pressed", "true");
  expect(api.saves).toEqual([]);

  await page.getByRole("button", { name: "Salvar e continuar" }).focus();
  await page.keyboard.press("Enter");
  await expect(stepHeading(page, "Etapa 5 de 6: Apresentação")).toBeFocused();
  await expect(page.getByText("Etapa salva.")).toBeVisible();
  expect(api.saves).toEqual([
    {
      path: "/api/profile/service-area",
      body: { version: 0, cities: ["Campinas"], neighborhoods: [], specialties: ["Alto padrão"] },
    },
  ]);

  await expect(page).toHaveURL("/configuracoes/perfil?etapa=apresentacao");
  await page.goBack();
  await expect(stepHeading(page, "Etapa 4 de 6: Atuação")).toBeFocused();
  await page.goto("/configuracoes/perfil?etapa=dados-bancarios");
  await page.getByRole("button", { name: "Salvar e concluir" }).click();
  await expect(page).toHaveURL("/configuracoes");
  await expect(page.getByText("Perfil salvo.")).toBeVisible();
});

test("unsaved changes hold every way out until the person decides", async ({ page }) => {
  await mockProfile(page, savedProfile);
  await page.goto("/configuracoes/perfil?etapa=identificacao");
  await page.getByRole("link", { name: /^CRECI/ }).click();
  await expect(stepHeading(page, "Etapa 2 de 6: CRECI")).toBeFocused();
  const role = page.getByRole("textbox", { name: "Cargo" });
  await role.fill("Gerente");
  const dialog = page.getByRole("alertdialog", { name: "Sair sem salvar?" });
  const stay = page.getByRole("button", { name: "Continuar editando" });

  const clients = page.getByRole("link", { name: "Clientes", exact: true });
  await clients.press("Enter");
  await expect(stay).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(clients).toBeFocused();

  await page.goBack();
  await expect(dialog).toBeVisible();
  await stay.click();
  await expect(page).toHaveURL("/configuracoes/perfil?etapa=creci");
  await expect(role).toHaveValue("Gerente");

  let asked = "";
  page.once("dialog", async (native) => {
    asked = native.type();
    await native.dismiss();
  });
  await page.evaluate(() => setTimeout(() => window.location.reload()));
  await expect.poll(() => asked).toBe("beforeunload");
  await expect(role).toHaveValue("Gerente");

  await clients.click();
  await page.getByRole("button", { name: "Sair sem salvar" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Clientes" })).toBeFocused();
  await page.goBack();
  await expect(role).toHaveValue("Corretora");
});

test("the page is held from the first letter on", async ({ page }) => {
  await mockProfile(page, savedProfile);
  await page.goto("/configuracoes/perfil?etapa=creci");
  const role = page.getByRole("textbox", { name: "Cargo" });
  await expect(role).toBeEditable();
  // Both in the page, with nothing between them: from outside, the click only sometimes comes this early.
  await role.evaluate(async (field: HTMLInputElement) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "Gerente");
    field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await Promise.resolve();
    document.querySelector<HTMLAnchorElement>('nav a[href="/clientes"]')!.click();
  });
  await page.getByRole("alertdialog", { name: "Sair sem salvar?" }).getByRole("button", { name: "Continuar editando" }).click();
  await expect(role).toHaveValue("Gerente");
});

test("on the phone, the menu closes and the page is left only after the answer", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await mockProfile(page, savedProfile);
  await page.goto("/configuracoes/perfil?etapa=creci");
  await page.getByRole("textbox", { name: "Cargo" }).fill("Gerente");
  await page.getByRole("button", { name: "Mais" }).click();
  await page.getByRole("link", { name: "Agenda" }).click();
  await expect(page.getByRole("alertdialog", { name: "Sair sem salvar?" })).toBeVisible();
  await page.getByRole("button", { name: "Continuar editando" }).click();
  await expect(page.getByRole("dialog", { name: "Mais opções" })).toBeHidden();
  await expect(stepHeading(page, "Etapa 2 de 6: CRECI")).toBeFocused();
  await page.getByRole("button", { name: "Mais" }).click();
  await page.getByRole("link", { name: "Agenda" }).click();
  await page.getByRole("button", { name: "Sair sem salvar" }).click();
  await expect(page).toHaveURL(/\/agenda(\?|$)/);
  await expect(page.getByRole("dialog")).toBeHidden();
});

test("a revealed value is gone after leaving the page and coming back", async ({ page }) => {
  const api = await mockProfile(page, savedProfile);
  await page.goto("/configuracoes/perfil?etapa=identificacao");
  await page.getByRole("button", { name: "Mostrar CPF" }).click();
  await expect(page.getByText("529.982.247-25")).toBeVisible();
  await page.getByRole("link", { name: "Clientes", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Clientes" })).toBeVisible();
  await expect(page.getByText("529.982.247-25")).toHaveCount(0);
  await page.goBack();
  await expect(page.getByRole("button", { name: "Mostrar CPF" })).toBeVisible();
  await expect(page.getByText("529.982.247-25")).toHaveCount(0);
  expect(api.reveals).toEqual(["document"]);
  const stored = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }]));
  expect(stored).not.toContain("52998224725");
});

test("a photo goes as raw bytes with progress, saves by itself and can be removed", async ({ page }) => {
  const api = await mockProfile(page, withPhoto(null));
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  let sent: { type: string | undefined; bytes: Buffer | null } | undefined;
  await page.route("**/api/profile/photo", async (route) => {
    const request = route.request();
    if (request.method() === "DELETE") {
      api.profile = withPhoto(null);
    } else {
      sent = { type: request.headers()["content-type"], bytes: request.postDataBuffer() };
      await held;
      api.profile = withPhoto(`${bucket}/foto?1`);
    }
    return route.fulfill({ json: { data: api.profile } });
  });
  await page.goto("/configuracoes/perfil?etapa=identificacao");
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Escolher foto" }).click();
  await (await chooser).setFiles({ name: "foto.png", mimeType: "image/png", buffer: pixel });
  await expect(page.getByRole("progressbar", { name: "Envio: Foto de perfil" })).toBeVisible();
  await expect(page.getByText(/^Enviando… \d+%$/)).toBeVisible();
  release();
  await expect(page.getByText("Foto salva.")).toBeVisible();
  await expect(page.getByRole("img", { name: "Sua foto de perfil" })).toBeVisible();
  expect(sent?.type).toBe("application/octet-stream");
  expect(sent?.bytes?.equals(pixel)).toBe(true);
  expect(api.saves).toEqual([]);

  await page.getByRole("button", { name: "Remover Foto de perfil" }).click();
  await expect(page.getByText("Foto removida.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Escolher foto" })).toBeFocused();
});

test("a refused or failed upload says why and allows another try", async ({ page }) => {
  await mockProfile(page, withPhoto(null));
  const wrongType = "Este arquivo não é uma imagem JPG, PNG ou WebP.";
  let fail = () => ({ status: 422, code: "validation_error", field: "photo", message: wrongType });
  await page.route("**/api/profile/photo", (route) => {
    const { status, ...error } = fail();
    return route.fulfill({ status, json: { error } });
  });
  await page.goto("/configuracoes/perfil?etapa=identificacao");
  const input = page.locator('input[type="file"]');
  await input.setInputFiles({ name: "foto.png", mimeType: "image/png", buffer: Buffer.from("texto") });
  await expect(page.getByText(wrongType)).toBeVisible();
  fail = () => ({ status: 502, code: "external_service_error", field: "photo", message: "Falhou" });
  await input.setInputFiles({ name: "foto.png", mimeType: "image/png", buffer: pixel });
  await expect(page.getByText("O envio falhou. Tente de novo.")).toBeVisible();
  await expect(page.getByText(wrongType)).toBeHidden();
});

test("a failed photo address is renewed once; the audited card waits for a click", async ({ page }) => {
  const api = await mockProfile(page, withPhoto(`${bucket}/foto?0`));
  let reads = 0;
  await page.route("**/api/profile", (route) =>
    route.fulfill({ json: { data: withPhoto(`${bucket}/foto?${reads++}`) } }),
  );
  await page.route(`${bucket}/**`, (route) => route.fulfill({ status: 403 }));
  await page.goto("/configuracoes/perfil?etapa=identificacao");
  await expect(page.getByRole("img", { name: "Sua foto de perfil" })).toHaveAttribute("src", /\?1$/);
  await page.waitForTimeout(500);
  expect(reads).toBe(2);

  await page.getByRole("link", { name: /^CRECI/ }).click();
  expect(api.reveals).toEqual([]);
  await page.getByRole("button", { name: "Ver foto", exact: true }).click();
  await expect(page.getByText("Não foi possível mostrar. Tente de novo.")).toBeVisible();
  await page.waitForTimeout(500);
  expect(api.reveals).toEqual(["creci_card"]);
});

test("a write is not sent when another person signed in on this browser", async ({ page, context }) => {
  const api = await mockProfile(page, savedProfile);
  await page.goto("/configuracoes/perfil?etapa=creci");
  await page.getByRole("textbox", { name: "Cargo" }).fill("Gerente");
  const bia = { ...owner, id: "0193e0a0-0000-7000-8000-000000000003", name: "Bia Exemplo" };
  await context.route("**/api/me", (route) => route.fulfill({ json: { data: bia } }));
  await page.getByRole("button", { name: "Salvar e continuar" }).click();
  await expect(page).toHaveURL("/");
  await expect(page.getByRole("heading", { level: 1, name: "Início" })).toBeVisible();
  expect(api.saves).toEqual([]);
});

test("no field can be typed in before the page can keep it", async ({ page }) => {
  await mockProfile(page, newProfile);
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/_next/static/**/*.js", async (route) => {
    await held;
    await route.continue();
  });
  await page.goto("/configuracoes/perfil", { waitUntil: "commit" });
  await expect(page.locator("input:enabled, select:enabled, textarea:enabled")).toHaveCount(0);
  release();
  await page.getByRole("textbox", { name: "Nome profissional" }).fill("Ana");
  await expect(page.getByRole("textbox", { name: "Nome profissional" })).toHaveValue("Ana");
});

for (const slug of ["contato", "dados-bancarios"]) {
  test(`${slug}: saved with the page left behind, the page on screen stays, and the way back has the step again`, async ({ page }) => {
    await mockProfile(page, savedProfile);
    const answer = Promise.withResolvers<void>();
    let sent = 0;
    await page.route(/\/api\/profile\/[a-z-]+$/, async (route) => {
      sent += 1;
      await answer.promise;
      return route.fallback();
    });
    await page.goto(`/configuracoes/perfil?etapa=${slug}`);
    await page.getByRole("button", { name: /^Salvar e/ }).click();
    await expect.poll(() => sent).toBe(1);
    await page.evaluate(() => {
      (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push("/clientes?novo=1");
    });
    const name = page.getByRole("dialog", { name: "Novo cliente" }).getByLabel("Nome");
    await name.fill("Leo Inventado");
    answer.resolve();
    await expect(page.getByText(slug === "contato" ? "Etapa salva." : "Perfil salvo.")).toHaveCount(1);
    await page.waitForTimeout(500);
    await expect(page).toHaveURL(/\/clientes\?novo=1$/);
    await expect(name).toHaveValue("Leo Inventado");
    await page.goBack();
    await expect(page).toHaveURL(new RegExp(`etapa=${slug}$`));
    const save = page.getByRole("button", { name: /^Salvar e/ }).filter({ visible: true });
    await expect(save).toHaveCount(1);
    await save.click();
    await expect.poll(() => sent).toBe(2);
  });
}

for (const width of [360, 1280]) {
  test.describe(`a photo that fails at ${width}px`, () => {
    const failure = (page: Page) => page.getByRole("alert").filter({ hasText: "O envio falhou. Tente de novo." });

    async function sendFromTheEnd(page: Page) {
      let release = () => {};
      const held = new Promise<void>((resolve) => (release = resolve));
      await mockProfile(page, withPhoto(null));
      await page.route("**/api/profile/photo", async (route) => {
        await held;
        return route.fulfill({ status: 502, json: { error: { code: "external_service_error", field: "photo", message: "Falhou" } } });
      });
      await page.setViewportSize({ width, height: 640 });
      await page.goto("/configuracoes/perfil?etapa=identificacao");
      const button = page.getByRole("button", { name: "Escolher foto" });
      await expect(button).toBeVisible();
      await page.evaluate(() => {
        document.documentElement.style.paddingBottom = "1000px";
      });
      await button.evaluate((element) => element.scrollIntoView({ block: "end" }));
      const chooser = page.waitForEvent("filechooser");
      await button.click();
      await (await chooser).setFiles({ name: "foto.png", mimeType: "image/png", buffer: pixel });
      await expect(page.getByRole("progressbar", { name: "Envio: Foto de perfil" })).toBeAttached();
      return { button, release };
    }

    test("shows why, and the focus stays where the click left it", async ({ page }) => {
      const { button, release } = await sendFromTheEnd(page);
      const focused = await page.evaluateHandle(() => document.activeElement);
      release();
      await expect(failure(page)).toBeVisible();
      await expect.poll(() => isUncovered(failure(page))).toBe(true);
      expect(await focused.evaluate((element) => element === document.activeElement)).toBe(true);
      await expect(button).toBeInViewport();
    });

    test("shows why when the click leaves the focus on the content around the button", async ({ page }) => {
      const { release } = await sendFromTheEnd(page);
      const content = page.locator("#conteudo");
      await content.evaluate((element) => element.focus({ preventScroll: true }));
      release();
      await expect(failure(page)).toBeVisible();
      await expect.poll(() => isUncovered(failure(page))).toBe(true);
      await expect(content).toBeFocused();
    });

    test("leaves alone who scrolled away from the button", async ({ page }) => {
      const { button, release } = await sendFromTheEnd(page);
      await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
      await expect(button).not.toBeInViewport();
      release();
      await expect(failure(page)).toBeAttached();
      await page.waitForTimeout(300);
      await expect(failure(page)).not.toBeInViewport();
    });

    test("leaves alone who went on to another field", async ({ page }) => {
      const { release } = await sendFromTheEnd(page);
      const name = page.getByLabel("Nome profissional");
      await name.focus();
      const before = await page.evaluate(() => window.scrollY);
      release();
      await expect(failure(page)).toBeAttached();
      await page.waitForTimeout(300);
      await expect(name).toBeFocused();
      expect(await page.evaluate(() => window.scrollY)).toBe(before);
    });
  });
}

for (const width of [320, 1280]) {
  for (const { file, way } of [
    { file: "foto.png", way: "next step" },
    { file: `${"a".repeat(180)}.png`, way: "another page" },
  ] as const) {
    test(`a photo that fails after the person went to ${way} says so, and does not stop them, at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await mockProfile(page, withPhoto(null));
      let refuse = () => {};
      const refused = new Promise<void>((resolve) => (refuse = resolve));
      await page.route("**/api/profile/photo", async (route) => {
        await refused;
        await route.fulfill({ status: 422, json: { error: { code: "validation_error", field: "photo", message: "Foto recusada." } } });
      });
      await page.goto("/configuracoes/perfil?etapa=identificacao");
      await page.getByLabel("Foto de perfil", { exact: true }).and(page.locator("input")).setInputFiles({ name: file, mimeType: "image/png", buffer: pixel });
      await expect(page.getByText(/^Enviando… \d+%$/)).toBeVisible();
      if (way === "next step") {
        await page.getByRole("button", { name: "Salvar e continuar" }).click();
        await expect(stepHeading(page, "Etapa 2 de 6: CRECI")).toBeFocused();
      } else {
        await page.getByRole("link", { name: "Fazer depois" }).click();
        await expect(page).toHaveURL(/\/$/);
      }
      refuse();
      const notice = page.getByRole("listitem").filter({
        hasText: `A foto “${file}” não foi enviada. Foto recusada. Para tentar de novo, abra Perfil, etapa Identificação.`,
      });
      await expect(notice).toBeVisible();
      const box = (await notice.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(width);
      expect(await notice.evaluate((node) => node.scrollWidth - node.clientWidth)).toBeLessThanOrEqual(0);
      await expectAccessible(page, width);
      const close = notice.getByRole("button", { name: "Fechar" });
      await expectInReach(close);
      await close.click();
      await expect(notice).toHaveCount(0);
    });
  }
}

for (const width of [320, 1280]) {
  test(`a removal that fails after the person went on says so in a notice that stays, at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await mockProfile(page, withPhoto(`${bucket}/foto?1`));
    let answer = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    await page.route("**/api/profile/photo", async (route) => {
      await answered;
      await route.fulfill({ status: 500, json: { error: { code: "internal_error", field: null, message: "Falhou" } } });
    });
    await page.goto("/configuracoes/perfil?etapa=identificacao");
    await page.getByRole("button", { name: "Remover Foto de perfil" }).click();
    await page.getByRole("button", { name: "Salvar e continuar" }).click();
    await expect(stepHeading(page, "Etapa 2 de 6: CRECI")).toBeFocused();
    answer();
    const notice = page.getByRole("listitem").filter({
      hasText: "Não deu para confirmar se a foto de perfil foi removida. Veja se ela ainda aparece em Perfil, etapa Identificação, antes de repetir.",
    });
    await expect(notice).toBeVisible();
    await expect(stepHeading(page, "Etapa 2 de 6: CRECI")).toBeFocused();
    await expectAccessible(page, width);
    await notice.getByRole("button", { name: "Fechar" }).click();
    await expect(notice).toHaveCount(0);
  });
}

test.describe("two uploads at the same time", () => {
  async function twoUploads(page: Page) {
    await mockProfile(page, withPhoto(null));
    const held: Route[] = [];
    await page.route("**/api/profile/photo", (route) => void held.push(route));
    await page.goto("/configuracoes/perfil?etapa=identificacao");
    for (const name of ["antiga.png", "nova.png"]) {
      await expect(stepHeading(page, "Etapa 1 de 6: Identificação")).toBeVisible();
      const input = page.getByLabel("Foto de perfil", { exact: true }).and(page.locator("input"));
      await input.setInputFiles({ name, mimeType: "image/png", buffer: pixel });
      await expect.poll(() => held.length).toBe(name === "nova.png" ? 2 : 1);
      await page.getByRole("button", { name: "Salvar e continuar" }).click();
      await expect(stepHeading(page, "Etapa 2 de 6: CRECI")).toBeVisible();
      if (name === "antiga.png") await page.getByRole("link", { name: "Voltar", exact: true }).click();
    }
    const [old, recent] = held;
    return {
      old,
      recent,
      save: async (route: Route) => {
        const read = page.waitForResponse("**/api/profile");
        await route.fulfill({ json: { data: withPhoto(null) } });
        await read;
      },
      refuse: (route: Route) =>
        route.fulfill({ status: 422, json: { error: { code: "validation_error", field: "photo", message: "Foto recusada." } } }),
      notice: (name: string) => page.getByRole("listitem").filter({ hasText: `A foto “${name}” não foi enviada.` }),
    };
  }

  test("the older one ends well, and the failure of the newer one stays told", async ({ page }) => {
    const { old, recent, save, refuse, notice } = await twoUploads(page);
    await refuse(recent);
    await expect(notice("nova.png")).toBeVisible();
    await save(old);
    // Longer than a notice takes to leave.
    await page.waitForTimeout(500);
    await expect(notice("nova.png")).toBeVisible();
  });

  for (const before of ["the newer one ends well", "the person closes the other notice"]) {
    test(`one fails just after ${before}, and is told`, async ({ page }) => {
      const { old, recent, save, refuse, notice } = await twoUploads(page);
      if (before === "the newer one ends well") {
        await save(recent);
        await refuse(old);
      } else {
        await refuse(recent);
        await notice("nova.png").getByRole("button", { name: "Fechar" }).click();
        await refuse(old);
      }
      await expect(notice("antiga.png")).toBeVisible();
      await page.waitForTimeout(500);
      await expect(notice("antiga.png")).toBeVisible();
      await expect(notice("nova.png")).toHaveCount(0);
    });
  }
});

const checkSince = "2026-12-26T13:00:00Z";
const withCheck = (check: Partial<NonNullable<Profile["creci_check"]>>, profile = savedProfile): Profile => ({
  ...profile,
  creci_check: { state: "not_asked", is_barred: false, since: null, reason: null, message: null, missing: [], history: [], ...check },
});
const history = ["refused", "card_opened", "asked"].map((event) => ({
  event,
  creci_number: "E-123",
  creci_state: "SP",
  reason: event === "refused" ? "registration_differs" : null,
  occurred_at: checkSince,
}));

test.describe("the check of the CRECI", () => {
  const heading = (page: Page) => page.getByRole("heading", { level: 3, name: "Conferência do CRECI" });

  test("nothing of it is on the page while it is off", async ({ page }) => {
    await mockProfile(page, savedProfile);
    await page.goto("/configuracoes/perfil?etapa=creci");
    await expect(page.getByText(/Ainda não conferimos com o CRECI\./)).toBeVisible();
    await expect(page.getByText(/conferência/i)).toHaveCount(0);
  });

  for (const width of [360, 1280]) {
    for (const colorScheme of ["light", "dark"] as const) {
      test(`its states, question and history have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        const api = await mockProfile(page, savedProfile);
        const states: [Profile, string][] = [
          [withCheck({ missing: ["creci_number", "creci_state", "creci_type", "creci_status", "creci_card"] }, newProfile), "CRECI ainda não conferido"],
          [withCheck({ state: "waiting", since: checkSince }), "Conferência pedida em 26/12/2026"],
          [withCheck({ state: "request_changed", since: checkSince }), "O pedido saiu da fila"],
          [withCheck({ state: "checked", since: checkSince }), "CRECI conferido em 26/12/2026"],
          [withCheck({ state: "data_changed", since: checkSince }), "A conferência não vale mais"],
          [withCheck({ state: "suspended", since: checkSince, reason: "reported" }), "Conferência suspensa em 26/12/2026"],
          [withCheck({ state: "refused", since: checkSince, reason: "registration_differs", history }), "Não conseguimos conferir"],
        ];
        for (const [profile, title] of states) {
          api.profile = profile;
          await page.goto("/configuracoes/perfil?etapa=creci");
          await expect(page.getByText(title, { exact: true })).toBeVisible();
          await expectAccessible(page, width);
        }
        await page.getByRole("button", { name: /^Histórico da conferência/ }).click();
        await expect(page.getByText("Você pediu a conferência")).toBeVisible();
        await expectAccessible(page, width);
        const button = page.getByRole("button", { name: "Pedir de novo" });
        await expectInReach(button);
        const box = (await button.boundingBox())!;
        if (width === 360) expect(box.width).toBeGreaterThan(250);
        else expect(box.y).toBeLessThan((await heading(page).boundingBox())!.y + 40);
        await button.click();
        await expect(page.getByRole("alertdialog", { name: "Pedir a conferência do CRECI?" })).toBeVisible();
        await expectAccessible(page, width);
      });
    }

    test(`by keyboard, from what is missing to the request, at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      const api = await mockProfile(page, withCheck({ missing: ["creci_card"] }));
      const bodies: unknown[] = [];
      await page.route("**/api/profile/creci-card", (route) => {
        api.profile = withCheck({});
        return route.fulfill({ json: { data: api.profile } });
      });
      await page.route("**/api/profile/creci-check-requests", (route) => {
        bodies.push(route.request().postDataJSON());
        api.profile = withCheck({ state: "waiting", since: checkSince });
        return route.fulfill({ json: { data: api.profile } });
      });
      await page.goto("/configuracoes/perfil?etapa=creci");
      await page.getByRole("link", { name: "Foto da carteira" }).focus();
      await page.keyboard.press("Enter");
      await expect(page.getByRole("button", { name: "Trocar foto" })).toBeFocused();
      const chooser = page.waitForEvent("filechooser");
      await page.keyboard.press("Enter");
      await (await chooser).setFiles({ name: "carteira.png", mimeType: "image/png", buffer: pixel });

      const ask = page.getByRole("button", { name: "Pedir conferência" });
      await expect(ask).toBeVisible();
      await ask.focus();
      await page.keyboard.press("Enter");
      const question = page.getByRole("alertdialog", { name: "Pedir a conferência do CRECI?" });
      await expect(question.getByRole("button", { name: "Cancelar" })).toBeFocused();
      await page.keyboard.press("Escape");
      await expect(ask).toBeFocused();
      expect(bodies).toEqual([]);
      await page.keyboard.press("Enter");
      await question.getByRole("button", { name: "Pedir conferência" }).focus();
      await page.keyboard.press("Enter");
      await expect(page.getByText("Conferência pedida em 26/12/2026")).toBeVisible();
      await expect(page.getByText("Pedido enviado.")).toBeVisible();
      await expect(heading(page)).toBeFocused();
      expect(bodies).toEqual([{ identification_version: 1, creci_version: 2, consent_version: 1 }]);

      const number = page.getByRole("textbox", { name: "Número do CRECI" });
      await number.fill("E-999");
      await number.press("Enter");
      const loss = page.getByRole("alertdialog", { name: "Mudar os dados do pedido?" });
      await expect(loss).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await expect(loss).toBeHidden();
      await expect(number).toBeFocused();
      expect(api.saves).toEqual([]);
    });
  }

  test("a lost answer is settled by what the profile says", async ({ page }) => {
    const api = await mockProfile(page, withCheck({}));
    await page.route("**/api/profile/creci-check-requests", (route) => {
      api.profile = withCheck({ state: "waiting", since: checkSince });
      return route.abort();
    });
    await page.goto("/configuracoes/perfil?etapa=creci");
    await page.getByRole("button", { name: "Pedir conferência" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Pedir conferência" }).click();
    await expect(page.getByText("Conferência pedida em 26/12/2026")).toBeVisible();
    await expect(page.getByText(/Não deu para confirmar/)).toHaveCount(0);
    await expect(heading(page)).toBeFocused();
  });
});

test("improves a text of the profile with the AI, undoes it, and saves only when asked", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  const api = await mockProfile(page, savedProfile);
  const improve = page.getByRole("button", { name: "Melhorar com IA: Apresentação" });
  await page.goto("/configuracoes/perfil?etapa=apresentacao");
  const field = page.getByRole("textbox", { name: "Apresentação" });
  await expect(field).toHaveValue("Atendo compra e venda.");
  await expect(improve).toHaveCount(0);

  await page.route("**/api/assistant", (route) =>
    route.fulfill({
      json: {
        data: {
          status: "off",
          text_version: 1,
          accepted: false,
          can_manage: false,
          has_conversations: false,
          enabled_at: null,
          enabled_by_name: null,
          personal_books: null,
          used_percent: null,
        },
      },
    }),
  );
  await page.route("**/api/assistant/text-improvements", (route) =>
    route.fulfill({ json: { data: { text: "Atendo quem compra e quem vende imóveis." } } }),
  );
  await page.reload();
  await expect(page.getByRole("button", { name: "Melhorar com IA: Experiência" })).toBeVisible();
  expect((await improve.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await improve.click();
  await expect(field).toHaveValue("Atendo quem compra e quem vende imóveis.");
  await expectAccessible(page, 360);
  await page.getByRole("button", { name: "Desfazer: Apresentação" }).click();
  await expect(field).toHaveValue("Atendo compra e venda.");
  await expect(improve).toBeFocused();

  await improve.click();
  await expect(field).toHaveValue("Atendo quem compra e quem vende imóveis.");
  expect(api.saves).toEqual([]);
  await page.getByRole("button", { name: "Salvar e continuar" }).click();
  await expect(stepHeading(page, "Etapa 6 de 6: Dados bancários")).toBeFocused();
  expect(api.saves).toEqual([
    {
      path: "/api/profile/presentation",
      body: {
        version: 5,
        presentation: "Atendo quem compra e quem vende imóveis.",
        languages: ["Português"],
        experience: "Dez anos.",
      },
    },
  ]);
});
