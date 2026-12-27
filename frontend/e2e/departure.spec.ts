import type { Page, Route } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const longName = "Bia Inventada de Souza Exemplo ".repeat(4).trim();
const property = "Apartamento Exemplo ".repeat(10).trim();
const member = { id: "membro-caio", name: "Caio Teste" };
const preview: Schemas["DeparturePreviewDto"] = {
  version: "marca",
  properties: {
    goes: {
      data: [{ id: "casa", code: "IM-0007", title: property, city: "Goiânia", has_rental_in_force: true }],
      total: 130,
    },
    held: { data: [{ id: "sala", code: "IM-0003", title: "Sala Exemplo", city: "Goiânia", has_rental_in_force: true }], total: 1 },
    stays: { data: [{ id: "loja", code: "IM-0004", title: "Loja Exemplo", city: "Goiânia", has_rental_in_force: false }], total: 1 },
    removed: 2,
    leaves_private_notes: true,
  },
  goes: { customers: 21, deals: 8 },
  held: { customers: 1, deals: 2 },
  stays: { customers: 5, deals: 0 },
  held_until: "2099-03-23",
  hold_days: 90,
  documents_kept_until: null,
  is_delivery_paused: false,
  has_referrals: true,
  attended_by_colleagues: 2,
  removed_customers: 1,
  held_deals: [
    {
      id: "retido",
      property_title: property,
      is_seen: true,
      contact: { id: "bia", name: longName },
      customer_is_mine: true,
      reasons: [{ reason: "proposal", recorded_on: "2026-12-10", ended_on: "2026-12-20", ended_as: "withdrawn" }],
    },
    {
      id: "oculto",
      property_title: null,
      is_seen: false,
      contact: null,
      customer_is_mine: false,
      reasons: [{ reason: "documentation", recorded_on: "2026-12-11", ended_on: null, ended_as: null }],
    },
  ],
  held_customers: [
    { id: "bia", name: longName, other_deals: [{ id: "outro", property_title: null }], other_deals_total: 1 },
  ],
  held_customers_total: 1,
  contestable_deals: [
    { id: "perdido", property_title: "Casa Exemplo", is_seen: true, contact: null, reason: "lost", happened_on: "2026-12-18" },
  ],
  contestable_total: 1,
  member: null,
  ownership_reviews: null,
};
const customer: Schemas["DepartureCustomerDto"] = {
  id: "bia",
  name: longName,
  deals: 2,
  closed_deals: [{ property_title: property, closed_on: "2026-11-05" }],
  closed_deals_total: 1,
};
const parts: Schemas["DepartureCustomerDetailDto"] = {
  agency_copy_days: 30,
  has_referrals: true,
  goes: [
    { field: "rg", document: null, changed_on: "2026-12-15", is_my_value: true },
    {
      field: null,
      document: { id: "arquivo", name: `${"documento-".repeat(15)}.pdf`, kind: "identity" },
      changed_on: null,
      is_my_value: true,
    },
  ],
  stays: [{ field: "profession", document: null, reason: "recorded_by_the_agency" }],
  has_mixed_deal: true,
};

async function serveRemoval(page: Page, name = member.name) {
  await serve(page, "owner");
  await page.route("**/api/departure-preview?*", (route) =>
    route.fulfill({ json: { data: { ...preview, member: { ...member, name }, ownership_reviews: { total: 3, repeated: 1 } } } }),
  );
  await page.route("**/api/member-departures/saida**", (route) =>
    route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } }),
  );
  const sent: Schemas["StartDepartureBody"][] = [];
  await page.route("**/api/member-departures/start", (route) => {
    const body = route.request().postDataJSON() as Schemas["StartDepartureBody"];
    sent.push(body);
    return body.code
      ? route.fulfill({ status: 201, json: { data: { id: "saida" } } })
      : route.fulfill({
          status: 422,
          json: { error: { code: "validation", field: "code", message: "Digite o código do aplicativo." } },
        });
  });
  return sent;
}

async function serve(page: Page, role: Schemas["RoleDto"]) {
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: {
        data: {
          ...owner,
          departures_enabled: true,
          workspaces: owner.workspaces?.map((account) => ({ ...account, kind: "agency", role })),
          workspace: owner.workspace && { ...owner.workspace, role },
        },
      },
    }),
  );
  await page.route("**/api/departure-preview**", (route) =>
    route.fulfill({
      json: {
        data: new URL(route.request().url()).searchParams.has("member_id")
          ? { ...preview, member, ownership_reviews: { total: 3, repeated: 1 } }
          : preview,
      },
    }),
  );
  await page.route("**/api/departure-preview/customers?*", (route) =>
    route.fulfill({ json: { data: [customer], meta: { page: 1, per_page: 20, total: 21 } } }),
  );
  await page.route("**/api/departure-preview/customers/bia", (route) => route.fulfill({ json: { data: parts } }));
}

// The lists start closed, one line each.
async function openLines(page: Page) {
  const closed = page.getByRole("main").locator('button[aria-expanded="false"][aria-labelledby$="-summary"]');
  await expect(closed).not.toHaveCount(0);
  for (const line of (await closed.all()).reverse()) await line.click();
  await expect(closed).toHaveCount(0);
}

const shot = (page: Page, file: string) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${file}.png`, fullPage: true }) : undefined;

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width} px, ${colorScheme}`, () => {
      test.beforeEach(async ({ page }) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      });

      test("a person sees what goes and what stays, and nothing is sent", async ({ page }) => {
        const sent: string[] = [];
        page.on("request", (request) => request.method() !== "GET" && sent.push(request.url()));
        await serve(page, "admin");
        await page.goto("/configuracoes/membros/sair");
        await expect(page.getByText("21 clientes e 8 negócios que você vê")).toBeVisible();
        // The lists are closed, and what has to be known before the button is not.
        await expect(page.getByText("2 imóveis removidos não vão. Para levar, restaure antes de sair.")).toBeVisible();
        await expect(page.getByText("Quem indicou um cliente só vai com você, com a observação e o motivo de não valer, se só você registrou e se quem indicou também for.")).toBeVisible();
        await expect(page.getByText("130 imóveis. Há imóveis com locação em vigor, que por enquanto não chegam à sua conta.")).toBeVisible();
        await expect(page.getByText(longName)).toHaveCount(0);
        await expectAccessible(page, width);
        await shot(page, `sair-fechada-${width}-${colorScheme}`);
        const line = page.getByRole("region", { name: "Negócios retidos" }).getByRole("button", { expanded: false });
        await line.focus();
        await page.keyboard.press("Enter");
        await expect(page.getByText("Negócio que você não acompanha mais")).toBeVisible();
        await openLines(page);
        await expect(page.getByRole("region", { name: "Imóveis que vão com você" })).toContainText("Mostrando 1 de 130.");
        await expectAccessible(page, width);
        await shot(page, `sair-${width}-${colorScheme}`);
        const opener = page.getByRole("button", { name: /^Ver o que vai e o que fica de/ });
        await opener.click();
        const sheet = page.getByRole("dialog", { name: "O que vai e o que fica" });
        await expect(sheet.getByText(/^Pode haver outros dados que você não via/)).toBeVisible();
        await expect(sheet.getByText(/é apagado depois de 30 dias da saída do cliente/)).toBeVisible();
        await expect(sheet.getByText("Quem indicou o cliente, com a observação e o motivo de não valer, a não ser que só você tenha registrado e que essa pessoa também vá.")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `sair-cliente-${width}-${colorScheme}`);
        await page.keyboard.press("Escape");
        await expect(opener).toBeFocused();
        expect(sent).toEqual([]);
      });

      test("a person leaves, after the page changed once", async ({ page }) => {
        await serve(page, "admin");
        let tries = 0;
        await page.route("**/api/departures/saida**", (route) =>
          route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } }),
        );
        await page.route("**/api/member-departures/start", async (route) => {
          tries += 1;
          if (tries === 1) {
            return route.fulfill({ status: 409, json: { error: { code: "conflict", message: "Mudou" } } });
          }
          await page.route("**/api/me", (me) =>
            me.fulfill({ json: { data: { ...owner, departures_enabled: true, workspaces: [], workspace: null } } }),
          );
          return route.fulfill({ status: 201, json: { data: { id: "saida" } } });
        });
        await page.goto("/configuracoes/membros/sair");
        const button = page.getByRole("button", { name: "Sair da imobiliária" });
        const sheet = page.getByRole("dialog", { name: /^Sair de / });
        await button.click();
        await expect(sheet.getByText("Não dá para desfazer.")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `sair-confirmar-${width}-${colorScheme}`);
        await sheet.getByLabel("Senha atual").fill("senha-de-teste");
        await page.keyboard.press("Enter");
        await expect(sheet).toBeHidden();
        await expect(page.locator(":focus")).toContainText("Algo mudou desde que você abriu esta página.");
        expect(tries).toBe(1);
        await expectAccessible(page, width);
        await button.click();
        await expect(sheet.getByLabel("Senha atual")).toHaveValue("");
        await sheet.getByLabel("Senha atual").fill("senha-de-teste");
        await sheet.getByRole("button", { name: "Sair da imobiliária" }).click();
        await expect(page).toHaveURL(/\/configuracoes\/seguranca\/saidas\/saida$/);
        await expect(page.getByText(/^Você saiu de /)).toBeVisible();
        expect(tries).toBe(2);
      });

      test("the owner sees what leaves with a person", async ({ page }) => {
        await serve(page, "owner");
        await page.goto(`/configuracoes/membros/${member.id}/remover`);
        await expect(page.getByRole("heading", { level: 1, name: "Remover Caio Teste" })).toBeVisible();
        await expect(page.getByText("21 clientes e 8 negócios", { exact: true })).toBeVisible();
        await expect(page.getByText("2 imóveis que Caio Teste removeu não saem. Só Caio Teste pode restaurar, e só antes da saída.")).toBeVisible();
        await expect(page.getByText("Quem indicou um cliente só vai para o corretor, com a observação e o motivo de não valer, se só ele registrou e se quem indicou também for.")).toBeVisible();
        await expect(page.getByRole("link", { name: "Revisar quem trouxe" })).toBeVisible();
        await expectAccessible(page, width);
        await openLines(page);
        await expect(page.getByRole("region", { name: "Imóveis que saem da imobiliária" })).toContainText("Mostrando 1 de 130.");
        await expectAccessible(page, width);
        await shot(page, `remover-${width}-${colorScheme}`);
      });

      test("the owner removes a person, with the code of the second step", async ({ page }) => {
        const sent = await serveRemoval(page);
        await page.goto(`/configuracoes/membros/${member.id}/remover`);
        await page.getByRole("button", { name: "Remover Caio Teste" }).click();
        const sheet = page.getByRole("dialog", { name: "Remover Caio Teste?" });
        await expect(sheet.getByLabel("Código do aplicativo")).toBeHidden();
        await sheet.getByLabel("Senha atual").fill("senha-de-teste");
        await page.keyboard.press("Enter");
        const code = sheet.getByLabel("Código do aplicativo");
        await expect(code).toBeFocused();
        await expect(sheet.getByLabel("Senha atual")).toHaveValue("senha-de-teste");
        await expectAccessible(page, width);
        await shot(page, `remover-codigo-${width}-${colorScheme}`);
        await code.fill("123456");
        await page.keyboard.press("Enter");
        await expect(page).toHaveURL(/\/configuracoes\/membros\/saidas\/saida$/);
        await expect(page.getByText("Caio Teste não faz mais parte da imobiliária.")).toBeVisible();
        expect(sent).toEqual([
          { member_id: member.id, version: "marca", current_password: "senha-de-teste" },
          { member_id: member.id, version: "marca", current_password: "senha-de-teste", code: "123456" },
        ]);
      });
    });
  }
}

test("the last step fits 320 px with a long name", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  const name = "Caio-".repeat(20) + "Teste";
  await serveRemoval(page, name);
  await page.goto(`/configuracoes/membros/${member.id}/remover`);
  const button = page.getByRole("button", { name: `Remover ${name}` });
  await page.getByRole("button", { name: "Ir para o fim da página" }).click();
  await expect(button).toBeFocused();
  await expectAccessible(page, 320);
  await button.click();
  const sheet = page.getByRole("dialog", { name: `Remover ${name}?` });
  await sheet.getByLabel("Senha atual").fill("senha-de-teste");
  await page.keyboard.press("Enter");
  await expect(sheet.getByLabel("Código do aplicativo")).toBeFocused();
  await expectAccessible(page, 320);
  const cut = await sheet.evaluate((node) => [...node.querySelectorAll("*")].some((child) => child.getBoundingClientRect().right > 320.5));
  expect(cut).toBe(false);
});

test("a removal keeps what was typed in another tab, which reads the customers again", async ({ page, context }) => {
  await serveRemoval(page);
  const other = await context.newPage();
  await serve(other, "owner");
  let reads = 0;
  other.on("request", (request) => {
    if (new URL(request.url()).pathname === "/api/contacts") reads += 1;
  });
  await other.goto("/clientes");
  // The empty list has a button of its own.
  await other.getByRole("button", { name: "Novo cliente" }).first().click();
  const name = other.getByRole("dialog", { name: "Novo cliente" }).getByLabel("Nome");
  await name.fill("Cliente Inventado");
  await page.goto(`/configuracoes/membros/${member.id}/remover`);
  await page.getByRole("button", { name: "Remover Caio Teste" }).click();
  const sheet = page.getByRole("dialog", { name: "Remover Caio Teste?" });
  await sheet.getByLabel("Senha atual").fill("senha-de-teste");
  await page.keyboard.press("Enter");
  await sheet.getByLabel("Código do aplicativo").fill("123456");
  const before = reads;
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/configuracoes\/membros\/saidas\/saida$/);
  await expect.poll(() => reads).toBeGreaterThan(before);
  await expect(name).toHaveValue("Cliente Inventado");
});

for (const width of [360, 1280]) {
  test(`the answer of a removal comes before the new terms at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await serveRemoval(page);
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => (answer = resolve));
    await page.route("**/api/member-departures/start", async (route) => {
      await waiting;
      await route.fulfill({ status: 201, json: { data: { id: "saida" } } });
    });
    await page.goto(`/configuracoes/membros/${member.id}/remover`);
    await page.getByRole("button", { name: "Remover Caio Teste" }).click();
    const sheet = page.getByRole("dialog", { name: "Remover Caio Teste?" });
    await sheet.getByLabel("Senha atual").fill("senha-de-teste");
    await page.keyboard.press("Enter");
    await expect(sheet.getByRole("button", { name: "Removendo…" })).toBeVisible();

    const pending_terms = {
      version: "1.1",
      effective_on: "2027-01-15",
      outdated: true,
      owns_an_account: true,
      active_workspace_id: owner.workspace?.id,
    };
    const user = { ...owner, departures_enabled: true, workspace: null, workspaces: undefined, pending_terms };
    await page.route("**/api/me", (route) => route.fulfill({ json: { data: user } }));
    const read = page.waitForResponse("**/api/me");
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await read;
    await expect(page.locator("[data-terms-notice]")).toContainText("Os Termos de uso mudaram.");
    await expect(page).toHaveURL(/\/remover$/);

    answer();
    await expect(page).toHaveURL(/\/novos-termos\?/);
    await expect(page.getByText("Caio Teste não faz mais parte da imobiliária.")).toBeVisible();
  });
}

const waiting: Schemas["MyDepartureDto"] = {
  id: "saida",
  agency_name: "Imobiliária Exemplo ".repeat(6).trim(),
  left_on: "2026-12-20",
  hold_days: 90,
  held_deals: 0,
  was_removed: false,
  commissions_to_answer: 0,
  without_commission: 0,
  open_requests: 0,
  requests_until: null,
  customers_arrived: 0,
  customers_waiting: 12,
  documents_erased_customers: 0,
  documents_until_customers: 0,
  properties_arrived: 0,
  properties_total: 2,
  is_delivery_paused: false,
  is_late: false,
};

// Who left an agency, in the page that creates an account. `read` answers what waits.
async function openNewAccount(page: Page, read: (route: Route) => Promise<void>, account: Partial<Schemas["CurrentUserDto"]> = {}) {
  let reads = 0;
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: { data: { ...owner, departures_enabled: true, agency_creation_enabled: true, workspaces: [], workspace: null, ...account } },
    }),
  );
  await page.route("**/api/departures?*", (route) => {
    reads += 1;
    return read(route);
  });
  // Who has an account is taken away before the page has loaded.
  await page.goto("/criar-conta", { waitUntil: "commit" });
  return () => reads;
}

const listOf = (departures: Schemas["MyDepartureDto"][]) => (route: Route) =>
  route.fulfill({ json: { data: departures, meta: { page: 1, per_page: 20, total: departures.length } } });
const whatWaits = (page: Page) => page.getByText(/esperam? por você\./);

for (const width of [320, 1280]) {
  test.describe(`a new account at ${width} px`, () => {
    test.beforeEach(async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ reducedMotion: "reduce" });
    });

    test("says what waits above the form, and takes nothing of what is typed when it arrives late", async ({ page }) => {
      let answer = () => {};
      const asked = new Promise<void>((resolve) => (answer = resolve));
      await openNewAccount(page, async (route) => {
        await asked;
        await listOf([waiting])(route);
      });
      await page.getByRole("radio", { name: /^Corretor individual/ }).click();
      const name = page.getByLabel("Nome da conta");
      await name.fill("Bia Exemplo");
      await expect(whatWaits(page)).toHaveCount(0);
      answer();
      await expect(whatWaits(page)).toHaveText("12 clientes e 2 imóveis esperam por você.");
      await expect(page.getByText(/Crie a conta individual para receber\.$/)).toBeVisible();
      await expect(name).toBeFocused();
      await expect(name).toHaveValue("Bia Exemplo");
      const above = await whatWaits(page).boundingBox();
      const form = await page.getByRole("group", { name: "Tipo da conta" }).boundingBox();
      expect(above!.y + above!.height).toBeLessThanOrEqual(form!.y);
      await expectAccessible(page, width);
      await shot(page, `criar-conta-espera-${width}`);
      await expect(page.getByRole("link", { name: "Ver sua saída" })).toHaveAttribute("href", "/configuracoes/seguranca/saidas/saida");
    });

    test("goes on with only the form when what waits cannot be read", async ({ page }) => {
      const reads = await openNewAccount(page, (route) =>
        route.fulfill({ status: 500, json: { error: { code: "internal", message: "Erro" } } }),
      );
      // The three tries of a read that fails.
      await expect.poll(reads, { timeout: 15_000 }).toBe(3);
      await expect(whatWaits(page)).toHaveCount(0);
      await expect(page.getByRole("main").getByRole("alert")).toHaveCount(0);
      await page.getByRole("radio", { name: /^Corretor individual/ }).click();
      await expect(page.getByLabel("CPF", { exact: true })).toBeEditable();
      await expectAccessible(page, width);
    });

    test("never offers another individual account to who has one", async ({ page }) => {
      // Início takes a while to answer, so that what the page being left shows is always seen.
      await page.route(({ pathname }) => pathname === "/", async (route) => {
        await new Promise((resolve) => setTimeout(resolve, 1_500));
        await route.fallback();
      });
      await page.addInitScript(() => {
        new MutationObserver(() => {
          if (document.body?.textContent?.includes("Crie a conta individual para receber")) sessionStorage.setItem("offered", "yes");
        }).observe(document, { childList: true, subtree: true, characterData: true });
      });
      await openNewAccount(page, listOf([waiting]), { workspaces: owner.workspaces, workspace: owner.workspace });
      await expect(page).toHaveURL("/");
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      expect(await page.evaluate(() => sessionStorage.getItem("offered"))).toBeNull();
    });
  });
}
