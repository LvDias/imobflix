import type { BrowserContext, Page } from "@playwright/test";
import { expectAccessible } from "./axe";
import type { components } from "../lib/api/schema";
import { newProfile } from "../features/profile/components/test-support";
import { expect, owner, test } from "./test";
import { openContactRows } from "./record-rows";

test.beforeEach(({ context }) => openContactRows(context));

const id = (end: string) => `0193e0a0-0000-7000-8000-0000000000${end}`;
const long = "Imobiliária Exemplo de Nome Muito Comprido Para Caber na Lista de Contas do Teste";
type Account = (typeof owner)["workspaces"] extends (infer One)[] | undefined ? One : never;
const first: Account = { id: owner.workspace!.id, name: long, kind: "agency", role: "admin", is_suspended: false };
const second: Account = { id: id("b2"), name: "I".repeat(80), kind: "agency", role: "broker", is_suspended: false };
const third: Account = { id: id("b3"), name: "Conta Três", kind: "individual", role: "owner", is_suspended: false };

async function serve(context: BrowserContext, start: { active?: string | null; mine?: Account[]; agencies?: boolean } = {}) {
  const session = {
    active: start.active === undefined ? first.id : start.active,
    mine: start.mine ?? [first, second, third],
    seen: [] as { method: string; path: string; shown: string | undefined; accepted: boolean }[],
    created: [] as { account: string; name: string }[],
    kept: { id: id("e1"), workspace_name: second.name },
  };
  const refuse = (status: number, code: string) => ({ status, json: { error: { code, message: "Erro", field: null } } });
  await context.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const method = request.method();
    if (path === "me") {
      const workspace = session.active ? { ...owner.workspace!, id: session.active } : null;
      return route.fulfill({ json: { data: { ...owner, workspace, workspaces: session.mine, agency_creation_enabled: start.agencies ?? false } } });
    }
    if (path === "workspaces") {
      const { name, kind } = request.postDataJSON();
      const created = { id: id("b9"), name, kind, role: "owner", is_suspended: false } as const;
      session.mine = [...session.mine, created];
      return route.fulfill({ status: 201, json: { data: { id: created.id, name } } });
    }
    if (path === "opened-invitation") {
      if (session.mine.some((account) => account.id === id("b8"))) return route.fulfill(refuse(409, "conflict"));
      if (method === "POST" && request.postDataJSON().token === "outro") {
        session.kept = { id: id("e2"), workspace_name: "Conta Oito" };
      }
      const invitation: components["schemas"]["OpenedInvitationDto"] = {
        ...session.kept,
        kind: "member",
        workspace_kind: "individual",
        role: "assistant",
        viewer: "recipient",
      };
      return route.fulfill({ json: { data: invitation } });
    }
    if (path === "opened-invitation/accept") {
      if (request.postDataJSON().invitation_id !== session.kept.id) return route.fulfill(refuse(409, "invitation_changed"));
      if (session.mine.some((account) => account.id === id("b8"))) return route.fulfill(refuse(409, "conflict"));
      const joined = { id: id("b8"), name: session.kept.workspace_name, kind: "individual", role: "assistant", is_suspended: false } as const;
      session.mine = [...session.mine, joined];
      return route.fulfill({ json: { data: { id: joined.id, name: joined.name, role: joined.role } } });
    }
    if (path === "active-workspace") {
      const wanted = request.postDataJSON().workspace_id;
      if (!session.mine.some((account) => account.id === wanted)) return route.fulfill(refuse(404, "not_found"));
      session.active = wanted;
      return route.fulfill({ json: { data: { ...owner.workspace!, id: wanted } } });
    }
    const shown = request.headers()["x-workspace-id"];
    const accepted = session.active !== null && shown === session.active;
    session.seen.push({ method, path, shown, accepted });
    if (!session.active) return route.fulfill(refuse(403, "workspace_choice_required"));
    if (!accepted) return route.fulfill(refuse(409, "workspace_changed"));
    const name = `Cliente da conta ${session.mine.findIndex((account) => account.id === session.active) + 1}`;
    const contact = { id: id("c1"), version: 1, contact_type: "person", name, whatsapp: "+5562999990000", profiles: [], labels: [], first_contact_on: "2026-12-01", legal_basis: "pre_contract" };
    if (path === "contacts" && method === "POST") {
      session.created.push({ account: session.active, name: request.postDataJSON().name });
      return route.fulfill({ status: 201, json: { data: contact } });
    }
    if (path === "profile") return route.fulfill({ json: { data: newProfile } });
    if (path === "finance/books") return route.fallback();
    if (path === `contacts/${contact.id}`) return route.fulfill({ json: { data: contact } });
    // Who did not arrive from an agency.
    if (path === `contacts/${contact.id}/arrival`) return route.fulfill({ json: { data: null } });
    const data = path === "contacts" && !new URL(route.request().url()).searchParams.has("arrival") ? [contact] : [];
    return route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length }, books: [] } });
  });
  return session;
}

async function open(page: Page, path: string, width = 1280, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

const switcher = (page: Page) => page.getByRole("button", { name: /^Conta ativa: / });
const account = (page: Page, name: string) => page.getByRole("list", { name: "Suas contas" }).getByRole("button", { name });
const customer = (page: Page, number: number) => page.getByText(`Cliente da conta ${number}`).filter({ visible: true });
const stopped = (page: Page) => page.getByRole("alert").filter({ hasText: "A conta ativa mudou em outra aba." });
const typedName = (page: Page) => page.getByRole("dialog", { name: "Novo cliente" }).getByLabel("Nome");
const missNotices = (page: Page) =>
  page.addInitScript(() => {
    BroadcastChannel.prototype.addEventListener = () => {};
  });

async function typeCustomer(page: Page) {
  await page.getByRole("button", { name: "Novo cliente" }).click();
  const sheet = page.getByRole("dialog", { name: "Novo cliente" });
  await sheet.getByLabel("Nome").fill("Texto da conta 1");
  await sheet.getByLabel("WhatsApp").fill("62999990000");
  await sheet.getByRole("radio", { name: "Eu trouxe" }).click();
}

for (const width of [360, 1024, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;
    const shot = (page: Page, name: string) =>
      process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${name}-${width}-${colorScheme}.png` }) : undefined;

    test(`the switcher and its question have no axe violations at ${at}`, async ({ page, context }) => {
      await serve(context);
      await open(page, "/", width, colorScheme);
      await expect(switcher(page)).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, "moldura");
      await switcher(page).hover();
      await expectAccessible(page, width);
      await shot(page, "moldura-mouse");
      await switcher(page).click();
      await expect(account(page, second.name)).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, "lista");
      expect((await account(page, third.name).boundingBox())?.height).toBeGreaterThanOrEqual(48);
    });

    test(`choosing an account has no axe violations at ${at}`, async ({ page, context }) => {
      await serve(context, { active: null });
      await open(page, "/", width, colorScheme);
      await expect(page.getByRole("heading", { level: 1, name: "Escolha uma conta" })).toBeVisible();
      await expect(page.getByRole("navigation")).toHaveCount(0);
      await expectAccessible(page, width);
      await shot(page, "escolha");
    });

    test(`the question of the e-mail link has no axe violations at ${at}`, async ({ page, context }) => {
      await serve(context);
      await open(page, `/financeiro/avisos?conta=${second.id}`, width, colorScheme);
      await expect(page.getByRole("alertdialog")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, "link");
    });

    test(`a stopped page has no axe violations and keeps the typed text at ${at}`, async ({ page, context }) => {
      const session = await serve(context);
      await missNotices(page);
      await open(page, "/clientes", width, colorScheme);
      await expect(customer(page, 1).first()).toBeVisible();
      await typeCustomer(page);
      session.active = second.id;
      await page.getByRole("button", { name: "Salvar", exact: true }).click();
      await expect(stopped(page)).toBeVisible();
      const name = typedName(page);
      await expect(name).toHaveValue("Texto da conta 1");
      await expect(name).toBeEditable({ editable: false });
      await name.selectText();
      expect(await name.evaluate((field: HTMLInputElement) => field.value.slice(field.selectionStart!, field.selectionEnd!))).toBe(
        "Texto da conta 1",
      );
      await expectAccessible(page, width);
      await expect(page.locator("[data-sonner-toast]")).toHaveCount(0);
      await shot(page, "parada");
      expect(session.created).toEqual([]);
    });
  }
}

test("two tabs: switching in one stops the other, and nothing of the first account stays after reloading", async ({
  page,
  context,
}) => {
  const session = await serve(context);
  await open(page, "/clientes");
  await expect(customer(page, 1).first()).toBeVisible();
  await typeCustomer(page);
  const other = await context.newPage();
  await open(other, "/clientes");
  await expect(customer(other, 1).first()).toBeVisible();

  await switcher(other).click();
  await account(other, third.name).click();
  await expect(other).toHaveURL("/");
  await expect(switcher(other)).toHaveAccessibleName("Conta ativa: Conta Três, Conta individual. Trocar de conta");
  await other.getByRole("link", { name: "Clientes", exact: true }).filter({ visible: true }).click();
  await expect(customer(other, 3).first()).toBeVisible();
  await expect(other.getByText("Cliente da conta 1")).toHaveCount(0);

  await expect(stopped(page)).toBeVisible();
  await expect(typedName(page)).toHaveValue("Texto da conta 1");
  await expect(page.getByText("Cliente da conta 3")).toHaveCount(0);
  await page.getByRole("button", { name: "Recarregar" }).click();
  await expect(switcher(page)).toHaveAccessibleName(/Conta Três/);
  await page.getByRole("link", { name: "Clientes", exact: true }).filter({ visible: true }).click();
  await expect(customer(page, 3).first()).toBeVisible();
  await expect(page.getByText("Cliente da conta 1")).toHaveCount(0);
  await expect(page.getByText("Texto da conta 1")).toHaveCount(0);
  expect(session.created).toEqual([]);
  expect(session.seen.filter(({ shown }) => !shown)).toEqual([]);
});

test("two tabs: a customer page left behind with typed text shows nothing of the first account after the switch", async ({
  page,
  context,
}) => {
  const session = await serve(context);
  await open(page, "/clientes");
  await page.getByRole("link", { name: "Cliente da conta 1" }).filter({ visible: true }).first().click();
  await page.getByRole("button", { name: "Editar Contato" }).click();
  await page.getByRole("dialog").getByLabel("Nome", { exact: true }).fill("Texto da conta 1");
  await page.goBack();
  await expect(page).toHaveURL("/clientes");

  const other = await context.newPage();
  await open(other, "/clientes");
  await switcher(other).click();
  await account(other, third.name).click();
  await expect(stopped(page)).toBeVisible();
  await page.getByRole("button", { name: "Recarregar" }).click();
  await expect(switcher(page)).toHaveAccessibleName(/Conta Três/);

  await page.goto(`/clientes/${id("c1")}`);
  await expect(customer(page, 3).first()).toBeVisible();
  await expect(page.getByText("Cliente da conta 1")).toHaveCount(0);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(session.created).toEqual([]);
  expect(session.seen.filter(({ method, accepted }) => method !== "GET" && accepted)).toEqual([]);
});

test("two tabs: a tab that missed the switch shows and saves nothing in the new account", async ({ page, context }) => {
  const session = await serve(context);
  await missNotices(page);
  await open(page, "/clientes");
  await expect(customer(page, 1).first()).toBeVisible();
  await typeCustomer(page);

  const other = await context.newPage();
  await open(other, "/clientes");
  await switcher(other).click();
  await account(other, third.name).click();
  await expect(switcher(other)).toHaveAccessibleName(/Conta Três/);

  await page.bringToFront();
  await page.getByRole("button", { name: "Salvar", exact: true }).click({ timeout: 5_000 }).catch(() => {});
  await expect(stopped(page)).toBeVisible();
  await expect(page.getByText("Cliente da conta 3")).toHaveCount(0);
  const fromPage: string[] = [];
  page.on("request", (request) => {
    if (request.url().includes("/api/") && !request.url().endsWith("/api/me")) fromPage.push(request.url());
  });
  await typedName(page).press("Enter");
  await page.waitForTimeout(1_500);
  expect(fromPage).toEqual([]);
  expect(session.created).toEqual([]);
  expect(session.seen.filter(({ method, accepted }) => method !== "GET" && accepted)).toEqual([]);

  await page.getByRole("button", { name: "Recarregar" }).click();
  await expect(switcher(page)).toHaveAccessibleName(/Conta Três/);
  await expect(page.getByText("Texto da conta 1")).toHaveCount(0);
});

test("a stopped page is dropped when the person leaves the old account and comes back to it", async ({ page, context }) => {
  const session = await serve(context);
  await missNotices(page);
  await open(page, "/clientes");
  await typeCustomer(page);
  session.active = third.id;
  await page.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(stopped(page)).toBeVisible();
  session.mine = [second, third];
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.getByText(`Você não tem mais acesso à conta ${long}.`)).toBeVisible();
  await expect(typedName(page)).toHaveCount(0);
  await expect(switcher(page)).toHaveAccessibleName(/Conta Três/);
});

test("a lost account leads to the choice, and the link of the e-mail waits for it", async ({ page, context }) => {
  const session = await serve(context);
  await open(page, "/clientes");
  await expect(customer(page, 1).first()).toBeVisible();
  session.active = null;
  session.mine = [third];
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.getByRole("heading", { level: 1, name: "Escolha outra conta" })).toBeVisible();
  await expect(page.getByText(`Você não tem mais acesso à conta ${long}.`)).toBeVisible();
  await expect(page.getByText("Cliente da conta 1")).toHaveCount(0);

  await page.goto(`/financeiro/avisos?conta=${first.id}`);
  await account(page, third.name).press("Enter");
  await expect(page.getByText("Não foi possível abrir este link.")).toBeVisible();
  await expect(page).toHaveURL(/\/financeiro\/avisos(\?livro=empresa)?$/);
});

test("a slow server only delays the choice: it arrives, sends one switch and opens the account", async ({ page, context }) => {
  const session = await serve(context, { active: null });
  const switches: string[] = [];
  for (const path of ["me", "active-workspace"]) {
    await context.route(`**/api/${path}`, async (route) => {
      if (path !== "me") switches.push(route.request().method());
      await new Promise((resolve) => setTimeout(resolve, 3_000));
      await route.fallback();
    });
  }
  await open(page, "/");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const choice = account(page, third.name);
  await expect(choice).toBeVisible();
  await choice.dblclick();
  await expect(choice).toContainText("Trocando…");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(switcher(page)).toHaveAccessibleName(`Conta ativa: ${third.name}, Conta individual. Trocar de conta`, { timeout: 15_000 });
  expect(switches).toEqual(["PUT"]);
  expect(session.active).toBe(third.id);
});

test("the profile asks once, before switching", async ({ page, context }) => {
  const session = await serve(context);
  let native = 0;
  page.on("dialog", (dialog) => (native++, dialog.accept()));
  await open(page, "/configuracoes/perfil");
  await page.getByRole("textbox", { name: "Nome profissional" }).fill("Texto novo");
  await switcher(page).press("Enter");
  await account(page, third.name).press("Enter");
  const question = page.getByRole("alertdialog", { name: "Descartar o que você digitou?" });
  await expect(question.getByRole("button", { name: "Continuar editando" })).toBeFocused();
  // For a few milliseconds after the question opens, Radix still gives Escape to the list behind it.
  await expect(async () => {
    await page.keyboard.press("Escape");
    await expect(question).toHaveCount(0, { timeout: 500 });
  }).toPass();
  await expect(account(page, third.name)).toBeFocused();
  expect(session.active).toBe(first.id);
  await account(page, third.name).press("Enter");
  await question.getByRole("button", { name: "Descartar e trocar" }).click();
  await expect(page).toHaveURL("/");
  expect(session.active).toBe(third.id);
  expect(native).toBe(0);
});

for (const [width, height] of [[320, 256], [640, 360]] as const) {
  for (const place of ["page", "sheet"]) {
    test(`Tab never leaves a field behind the notice or the top at ${width}x${height}, in the ${place}`, async ({ page, context }) => {
      const session = await serve(context);
      await missNotices(page);
      await open(page, place === "page" ? "/configuracoes/perfil" : "/clientes", width);
      await page.setViewportSize({ width, height });
      if (place === "sheet") {
        await typeCustomer(page);
        await page.getByRole("button", { name: "Mais dados" }).click();
      } else await expect(page.getByRole("textbox", { name: "Nome profissional" })).toBeVisible();
      session.active = second.id;
      await page.evaluate(() => window.dispatchEvent(new Event("focus")));
      await expect(stopped(page)).toBeVisible();
      if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/faixa-${place}-${width}x${height}.png` });
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      const seen: string[] = [];
      for (let step = 0; step < 40; step++) {
        await page.keyboard.press("Tab");
        const look = () => page.evaluate(() => {
          const field = document.activeElement!;
          if (!field.matches("input, textarea, select")) return { name: field.textContent, field: false, hidden: "" };
          const { x, y, width, height } = field.getBoundingClientRect();
          // The browser may leave the inner space below the last line of a tall field out of view.
          const covered = [y + 2, y + height - (field.matches("textarea") ? 9 : 2)].filter((edge) => {
            const top = document.elementFromPoint(x + width / 2, edge);
            return !top || !(field.contains(top) || top.contains(field) || field.closest("label, div")!.contains(top));
          });
          return { name: field.id, field: true, hidden: covered.length > 0 ? `${field.id} ${y}..${y + height}` : "" };
        });
        // Safari scrolls to the field only in the next frame.
        await expect.poll(async () => (await look()).hidden).toBe("");
        const at = await look();
        if (at.field) seen.push(at.name ?? "");
        if (at.name === "Recarregar") break;
      }
      expect(seen.length).toBeGreaterThan(place === "page" ? 1 : 4);
      await expect(page.getByRole("button", { name: "Recarregar" })).toBeInViewport({ ratio: 1 });
    });
  }
}

for (const width of [360, 1280]) {
  test(`stopped behind the question, the sheet still takes the mouse and scrolls at ${width}px`, async ({ page, context }) => {
    const session = await serve(context);
    await missNotices(page);
    await open(page, "/clientes", width);
    await page.setViewportSize({ width, height: 420 });
    await typeCustomer(page);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("alertdialog")).toBeVisible();
    session.active = second.id;
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(stopped(page)).toBeVisible();
    await typedName(page).scrollIntoViewIfNeeded();
    await typedName(page).dblclick({ position: { x: 25, y: 15 } });
    expect(await typedName(page).evaluate((field: HTMLInputElement) => field.selectionEnd! - field.selectionStart!)).toBeGreaterThan(0);
  });

  test(`stopped behind the account list, the text of the page can be reached at ${width}px`, async ({ page, context }) => {
    const session = await serve(context);
    await missNotices(page);
    await open(page, "/configuracoes/perfil", width);
    const field = page.getByRole("textbox", { name: "Nome profissional" });
    await field.fill("Texto novo");
    await switcher(page).click();
    await expect(account(page, second.name)).toBeVisible();
    session.active = second.id;
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(stopped(page)).toBeVisible();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await field.dblclick({ position: { x: 25, y: 15 } });
    expect(await field.evaluate((node: HTMLInputElement) => node.selectionEnd! - node.selectionStart!)).toBeGreaterThan(0);
  });
}

const shoot = (page: Page, name: string) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${name}.png` }) : undefined;
const title = (page: Page, name: string) => page.getByRole("heading", { level: 1, name });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`a second account is created, opened or left for later at ${width}px ${colorScheme}`, async ({ page, context }) => {
      const session = await serve(context, { mine: [first], agencies: true });
      const shot = (name: string) => shoot(page, `${name}-${width}-${colorScheme}`);
      await open(page, "/", width, colorScheme);
      await switcher(page).click();
      const sheet = page.getByRole("dialog", { name: "Suas contas" });
      await expect(sheet.getByRole("button", { name: "Criar conta individual" })).toBeVisible();
      await expectAccessible(page, width);
      await shot("lista-uma");
      await sheet.getByRole("button", { name: "Criar conta individual" }).click();
      await expect(page).toHaveURL("/criar-conta?tipo=individual");
      await expect(title(page, "Criar conta individual")).toBeVisible();
      await expect(page).toHaveTitle(/^Criar conta individual/);
      await expect(page.getByLabel("CPF", { exact: true })).toBeEnabled();
      await expectAccessible(page, width);
      await shot("criar-individual");
      await page.goto("/criar-conta?tipo=imobiliaria");
      await page.getByLabel("Nome da conta").fill(second.name);
      await page.getByLabel("CNPJ", { exact: true }).fill("11222333000181");
      await expectAccessible(page, width);
      await shot("criar-imobiliaria");
      await page.getByRole("button", { name: "Criar imobiliária" }).click();
      await expect(title(page, "A conta está pronta")).toBeFocused();
      await expectAccessible(page, width);
      await shot("conta-pronta");
      expect(session.active).toBe(first.id);
      await page.getByRole("button", { name: "Ficar na conta atual" }).click();
      await expect(page).toHaveURL("/");
      await switcher(page).click();
      await expect(account(page, second.name)).toBeVisible();
      await expectAccessible(page, width);
      await shot("lista-varias");
    });

    test(`an invitation keeps the current account at ${width}px ${colorScheme}`, async ({ page, context }) => {
      const session = await serve(context, { mine: [first] });
      await open(page, "/convite", width, colorScheme);
      await page.getByRole("button", { name: "Aceitar convite" }).click();
      await expect(title(page, "Convite aceito")).toBeFocused();
      await expectAccessible(page, width);
      await shoot(page, `convite-aceito-${width}-${colorScheme}`);
      expect(session.active).toBe(first.id);
      await page.getByRole("button", { name: "Abrir a conta" }).click();
      await expect(page).toHaveURL("/");
      await expect(switcher(page)).toHaveAccessibleName(/^Conta ativa: I{80}, Conta individual\./);
      expect(session.active).toBe(id("b8"));
      await page.goto("/convite");
      await expect(title(page, "Você já aceitou este convite")).toBeVisible();
      await expectAccessible(page, width);
      await shoot(page, `convite-repetido-${width}-${colorScheme}`);
    });
  }
}

test("an accepted invitation says so in a second tab, after a reload and from its link", async ({ page, context }) => {
  const session = await serve(context, { mine: [first] });
  const other = await context.newPage();
  await open(other, "/convite", 360);
  const accept = other.getByRole("button", { name: "Aceitar convite" });
  await expect(accept).toBeVisible();
  await open(page, "/convite");
  await page.getByRole("button", { name: "Aceitar convite" }).click();
  await expect(title(page, "Convite aceito")).toBeVisible();
  await accept.click();
  await expect(other.getByText("Você já participa desta conta. Ela aparece na sua lista de contas.")).toBeVisible();
  await expect(other.getByRole("button", { name: "Ir para o Início" })).toBeFocused();
  await expectAccessible(other, 360);
  await other.reload();
  await expect(title(other, "Você já aceitou este convite")).toBeVisible();
  await other.goto("/entrar");
  await other.goto("/convite#token=usado");
  await expect(title(other, "Você já aceitou este convite")).toBeVisible();
  await expect(other).toHaveURL("/convite");
  await other.getByRole("button", { name: "Ir para o Início" }).click();
  await expect(other).toHaveURL("/");
  expect(session.mine).toHaveLength(2);
  expect(session.active).toBe(first.id);
});

for (const [answer, start] of [
  ["Aceitar convite", "Nada foi aceito."],
  ["Agora não", "Nada foi recusado."],
] as const) {
  test(`${answer} in a tab left behind by another invitation does nothing to either`, async ({ page, context }) => {
    const session = await serve(context, { mine: [first] });
    await open(page, "/convite#token=primeiro", 360);
    await expect(title(page, `Convite para ${second.name}`)).toBeVisible();
    const other = await context.newPage();
    await open(other, "/convite#token=outro");
    await expect(title(other, "Convite para Conta Oito")).toBeVisible();
    await page.getByRole("button", { name: answer }).click();
    await expect(page.getByRole("alert").filter({ hasText: start })).toContainText("agora mostra o da conta Conta Oito.");
    await expect(title(page, "Convite para Conta Oito")).toBeVisible();
    expect(session.mine).toHaveLength(1);
    await other.getByRole("button", { name: "Aceitar convite" }).click();
    await expect(title(other, "Convite aceito")).toBeVisible();
    await expect(other.getByText("Conta Oito")).toBeVisible();
  });
}

for (const width of [360, 1280]) {
  test(`an invitation never answered is not taken for the one accepted in another tab at ${width}px`, async ({ page, context }) => {
    const session = await serve(context, { mine: [first] });
    await open(page, "/convite#token=primeiro", width);
    await expect(title(page, `Convite para ${second.name}`)).toBeVisible();
    const other = await context.newPage();
    await open(other, "/convite#token=outro");
    await other.getByRole("button", { name: "Aceitar convite" }).click();
    await expect(title(other, "Convite aceito")).toBeVisible();
    await page.getByRole("button", { name: "Aceitar convite" }).click();
    await expect(title(page, "Nada foi aceito")).toBeFocused();
    await expect(page.getByText(`Para aceitar o da conta ${second.name}, abra o link dele de novo.`)).toBeVisible();
    await expectAccessible(page, width);
    await shoot(page, `nada-aceito-${width}`);
    expect(session.mine).toHaveLength(2);
  });
}

test("the new account is left for later by keyboard at 320x256", async ({ page, context }) => {
  await serve(context, { mine: [first], agencies: true });
  await open(page, "/criar-conta?tipo=imobiliaria");
  await page.setViewportSize({ width: 320, height: 256 });
  await page.getByLabel("Nome da conta").fill(second.name);
  await page.getByLabel("CNPJ", { exact: true }).fill("11222333000181");
  await page.keyboard.press("Enter");
  await expect(title(page, "A conta está pronta")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Abrir a conta" })).toBeFocused();
  await page.keyboard.press("Tab");
  const stay = page.getByRole("button", { name: "Ficar na conta atual" });
  await expect(stay).toBeFocused();
  await expect(stay).toBeInViewport({ ratio: 1 });
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/");
});

test("leaving the profile for a new account asks only once", async ({ page, context }) => {
  await serve(context, { agencies: true });
  const dialogs: string[] = [];
  page.on("dialog", (dialog) => {
    dialogs.push(dialog.type());
    void dialog.accept();
  });
  await open(page, "/configuracoes/perfil");
  const field = page.getByRole("main").getByRole("textbox").first();
  await field.click();
  await field.pressSequentially("X");
  await switcher(page).click();
  await page.getByRole("button", { name: "Criar imobiliária" }).click();
  await page.getByRole("button", { name: "Descartar e sair" }).click();
  await expect(page).toHaveURL("/criar-conta?tipo=imobiliaria");
  await expect(title(page, "Criar imobiliária")).toBeVisible();
  expect(dialogs).toEqual([]);
});
