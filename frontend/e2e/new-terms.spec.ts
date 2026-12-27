import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type User = components["schemas"]["CurrentUserDto"];

const terms = { version: "1.1", effective_on: "2027-01-15", owns_an_account: false };
const example = "/componentes/novos-termos";
// As the API answers: without the accounts.
const outdated: User = { ...owner, workspace: null, workspaces: undefined, pending_terms: {
    ...terms,
    outdated: true,
    active_workspace_id: owner.workspace?.id,
    owns_an_account: true,
  },
};

async function serve(page: Page, user: User) {
  const api = { user, accepted: owner, sent: [] as unknown[] };
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: api.user } }));
  await page.route("**/api/assistant/conversations?*", (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
  );
  await page.route("**/api/me/terms-acceptances**", (route) => {
    if (route.request().method() === "GET") {
      const data = [{ version: "0.1", accepted_at: "2026-12-21T15:00:00Z" }];
      return route.fulfill({ json: { data, meta: { page: 1, per_page: 100, total: 1 } } });
    }
    api.sent.push(route.request().postDataJSON());
    api.user = api.accepted;
    return route.fulfill({ json: { data: { version: terms.version, accepted_at: "2027-01-15T15:00:00Z" } } });
  });
  return api;
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the page has no axe violations at ${width}-${colorScheme}, and accepts what it showed`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      const api = await serve(page, outdated);
      await page.goto(example);
      await expect(page.getByText("Valem desde 15/01/2027.")).toBeVisible();
      await expect(page.getByRole("heading", { level: 3 })).toHaveText([
        "Versão 1.1, de 15/01/2027",
        "Versão 1.0, de 30/12/2026",
      ]);
      await page.getByRole("button", { name: "Aceitar e continuar" }).click();
      await expect(page.getByText("Para continuar, aceite os termos.")).toBeVisible();
      await expectAccessible(page, width);
      const box = page.getByRole("checkbox");
      await expect(box).toBeFocused();
      await page.keyboard.press("Space");
      await page.getByRole("button", { name: "Aceitar e continuar" }).click();
      await expect(page.getByText("Aceite registrado.")).toBeVisible();
      await expect(page).toHaveURL("/");
      expect(api.sent).toEqual([{ version: "1.1", accepted: true }]);
    });
  }
}

for (const width of [360, 1280]) {
  test(`who has to accept only opens the terms and Segurança at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await serve(page, outdated);
    await page.goto("/clientes?pagina=2");
    await expect(page).toHaveURL("/novos-termos?voltar=%2Fclientes%3Fpagina%3D2");
    // The list of versions of the product is still empty: a text that is not here is never offered.
    await expect(page.getByText("Não foi possível carregar os textos.")).toBeVisible();
    await expect(page.getByRole("checkbox")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Sair" })).toBeVisible();
    await expect(page.locator("main")).toHaveCount(1);
    await expect(page.getByRole("navigation")).toHaveCount(0);
    await expectAccessible(page, width);
    await page.goto("/configuracoes/seguranca");
    await expect(page.getByText("Uma versão nova espera o seu aceite.")).toBeVisible();
    await expect(page).toHaveURL("/configuracoes/seguranca");
  });

  test(`Início says when the terms change, above everything, at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await serve(page, { ...owner, pending_terms: { ...terms, outdated: false } });
    await page.goto("/");
    await expect(page.getByText(/mudam em 15\/01\/2027\./)).toBeVisible();
    await expectAccessible(page, width);
    await page.getByRole("link", { name: "Ver o que mudou" }).click();
    await expect(page).toHaveURL("/novos-termos");
    await expect(page.getByRole("link", { name: "Voltar" })).toBeVisible();
  });
}

const withoutAccount: User = { ...owner, workspace: null, workspaces: [] };

for (const [path, accepted] of [
  ["/clientes?pagina=2", owner],
  ["/convite", owner],
  ["/criar-conta", withoutAccount],
] as const) {
  test(`who came from ${path} accepts and goes back to it`, async ({ page }) => {
    const api = await serve(page, outdated);
    api.accepted = accepted;
    await page.route("**/api/opened-invitation", (route) =>
      route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado", field: null } } }),
    );
    await page.goto(path);
    const search = `?voltar=${encodeURIComponent(path)}`;
    await expect(page).toHaveURL(`/novos-termos${search}`);
    await page.goto(example + search);
    await page.getByRole("checkbox").click();
    await page.getByRole("button", { name: "Aceitar e continuar" }).click();
    await expect(page.getByText("Aceite registrado.")).toBeVisible();
    await expect(page).toHaveURL(path);
  });
}

test("who does not want to accept opens Segurança", async ({ page }) => {
  await serve(page, outdated);
  await page.goto(example);
  await page.getByRole("link", { name: "Abrir Segurança" }).click();
  await expect(page).toHaveURL("/configuracoes/seguranca");
  await expect(page.getByRole("heading", { level: 1, name: "Segurança" })).toBeVisible();
});

for (const width of [360, 1280]) {
  test(`who does not accept still reads and erases their own conversations at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await serve(page, outdated);
    const at = "2026-12-23T17:05:00Z";
    let data = [{ id: "guardada", status: "open", read_only_reason: null, created_at: at, last_message_at: at }];
    const accounts: (string | undefined)[] = [];
    await page.route("**/api/assistant/conversations?*", (route) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } }),
    );
    await page.route("**/api/assistant/conversations/guardada", (route) => {
      accounts.push(route.request().headers()["x-workspace-id"]);
      data = [];
      return route.fulfill({ status: 204 });
    });
    await page.goto(example);
    await expect(page.getByText("Quem participa das suas contas continua usando.")).toBeVisible();
    await page.getByRole("button", { name: "Suas conversas" }).click();
    await expect(page.getByRole("heading", { name: "Suas conversas" })).toBeFocused();
    await expect(page.getByRole("button", { name: "Conversa de 23/12/2026 14:05", exact: true })).toBeVisible();
    await expectAccessible(page, width);
    await page.getByRole("button", { name: "Apagar conversa de 23/12/2026 14:05" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Apagar conversa" }).click();
    await expect(page.getByText("Nenhuma conversa guardada")).toBeVisible();
    expect(accounts).toEqual([owner.workspace?.id]);
    await page.getByRole("button", { name: "Fechar" }).click();
    await expect(page.getByRole("button", { name: "Suas conversas" })).toBeFocused();
  });
}

const nothing = { data: [], total: 0 };
const leavingPreview: components["schemas"]["DeparturePreviewDto"] = {
  version: "marca",
  properties: { goes: nothing, held: nothing, stays: nothing, removed: 0, leaves_private_notes: false },
  goes: { customers: 2, deals: 1 },
  held: { customers: 0, deals: 0 },
  stays: { customers: 0, deals: 0 },
  held_until: null,
  hold_days: 90,
  documents_kept_until: null,
  is_delivery_paused: false,
  attended_by_colleagues: 0,
  removed_customers: 0,
  held_deals: [],
  held_customers: [],
  held_customers_total: 0,
  contestable_deals: [],
  contestable_total: 0,
  member: null,
  ownership_reviews: null,
};

for (const width of [360, 1280]) {
  test(`who does not accept leaves the agency at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    const id = owner.workspace!.id;
    const name = "Imobiliária Exemplo de Nome Bem Comprido";
    const terms = { ...outdated.pending_terms!, owns_an_account: false, active_workspace_id: null };
    const api = await serve(page, {
      ...outdated,
      departures_enabled: true,
      pending_terms: { ...terms, agencies_to_leave: [{ id, name }] },
    });
    const sent: unknown[] = [];
    await page.route("**/api/active-workspace", (route) => {
      sent.push(route.request().postDataJSON());
      api.user = { ...api.user, pending_terms: { ...api.user.pending_terms!, active_workspace_id: id } };
      return route.fulfill({ json: { data: { id } } });
    });
    await page.route("**/api/departure-preview", (route) => route.fulfill({ json: { data: leavingPreview } }));
    await page.route("**/api/member-departures/start", (route) => {
      sent.push([route.request().headers()["x-workspace-id"], route.request().postDataJSON()]);
      api.user = { ...api.user, pending_terms: terms };
      return route.fulfill({ status: 201, json: { data: { id: "saida" } } });
    });
    await page.goto(example);
    const way = page.getByRole("button", { name: `Ver a saída de ${name}` });
    await expect(way).toBeVisible();
    await expectAccessible(page, width);
    await way.click();
    await expect(page).toHaveURL("/novos-termos/sair");
    await expect(page.getByRole("heading", { level: 1, name: `Sair de ${name}` })).toBeVisible();
    await expect(page.getByText("2 clientes e 1 negócio que você vê")).toBeVisible();
    await expect(page.getByRole("navigation")).toHaveCount(0);
    await expectAccessible(page, width);

    await page.getByRole("button", { name: "Sair da imobiliária" }).click();
    const sheet = page.getByRole("dialog", { name: `Sair de ${name}?` });
    await sheet.getByLabel("Senha atual").fill("senha-de-teste");
    await expectAccessible(page, width);
    await page.keyboard.press("Enter");
    await expect(page.getByText(`Você saiu de ${name}. Para ver a sua saída, aceite os novos Termos.`)).toBeVisible();
    await expect.poll(() => new URL(page.url()).searchParams.get("voltar")).toBe("/configuracoes/seguranca/saidas/saida");
    expect(sent).toEqual([
      { workspace_id: id },
      [id, { member_id: null, version: "marca", current_password: "senha-de-teste" }],
    ]);
    await page.goto(example);
    await expect(page.getByRole("button", { name: "Aceitar e continuar" })).toBeVisible();
    await expect(way).toHaveCount(0);
  });
}

type RequestToAnswer = components["schemas"]["RequestToAnswerDto"];
const asked = { kind: "erasure", recorded_on: "2027-01-10", answer_until: "2099-01-20", is_attached: false } as const;
const departure = {
  departure_id: "saida",
  agency_name: "Outra Imobiliária de Nome Bem Comprido",
  contested_before: false,
  has_arrived: true,
  has_own_erasure_request: false,
  has_properties: false,
  is_held: false,
  was_removed: false,
};

for (const width of [320, 1280]) {
  test(`who did not accept answers what customers asked for at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    const api = await serve(page, outdated);
    let rows: RequestToAnswer[] = [
      {
        ...asked,
        id: "da-equipe",
        customer_name: "Caio Exemplo",
        contest: { workspace_id: "outra-conta", account_name: "Imobiliária Exemplo", reason: "Pediu por telefone." },
      },
      { ...asked, id: "de-quem-saiu", answer_until: null, customer_name: "Bia I.", departure },
    ];
    const contests: unknown[] = [];
    await page.route("**/api/me/requests-to-answer?*", (route) =>
      route.fulfill({ json: { data: rows, meta: { page: 1, per_page: 20, total: rows.length } } }),
    );
    await page.route("**/api/active-workspace", (route) => {
      const id = route.request().postDataJSON().workspace_id;
      api.user = { ...outdated, pending_terms: { ...outdated.pending_terms!, active_workspace_id: id } };
      return route.fulfill({ json: { data: { id } } });
    });
    await page.route("**/api/erasure-requests/da-equipe/contest", (route) => {
      contests.push([route.request().headers()["x-workspace-id"], route.request().postDataJSON()]);
      rows = rows.slice(1);
      return route.fulfill({ status: 204 });
    });
    await page.goto(example);
    await expect(page.getByText(/Você pode responder antes de aceitar\./)).toBeVisible();
    await expectAccessible(page, width);
    await page.getByRole("link", { name: "Ver pedidos" }).click();
    await expect(page).toHaveURL("/novos-termos/pedidos");
    await expect(page.getByRole("heading", { level: 1, name: "Pedidos de clientes" })).toBeVisible();
    await expect(page.getByRole("navigation")).toHaveCount(0);
    await expect(page.getByText(/Antes de aceitar, você só pode contestar\./)).toBeVisible();
    await expectAccessible(page, width);

    await page.getByRole("button", { name: "Contestar: os dados de Caio Exemplo" }).click();
    const sheet = page.getByRole("dialog", { name: "Contestar o pedido" });
    await expect(sheet).toBeVisible();
    await expect(page).toHaveURL("/novos-termos/pedidos");
    await sheet.getByLabel("Motivo da contestação").fill("Ainda atendo");
    await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Enviar contestação" }).click();
    await expect(page.getByText("Contestação enviada.")).toBeVisible();
    await expect(page.getByRole("button", { name: /Caio Exemplo/ })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Contestar: os dados de Bia I." })).toBeVisible();
    expect(contests).toEqual([["outra-conta", { reason: "Ainda atendo", is_attached: false }]]);
    await page.getByRole("link", { name: "Voltar" }).click();
    await expect(page).toHaveURL("/novos-termos");
  });
}

test("before the date, the page has a way back and nothing about refusing", async ({ page }) => {
  await serve(page, { ...owner, pending_terms: { ...terms, outdated: false } });
  await page.goto(`${example}?voltar=${encodeURIComponent("/clientes?pagina=2")}`);
  await expect(page.getByText("Valem a partir de 15/01/2027.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Se você não quiser aceitar" })).toHaveCount(0);
  await expectAccessible(page, 1280);
  await page.getByRole("link", { name: "Voltar" }).click();
  await expect(page).toHaveURL("/clientes?pagina=2");
});

for (const [width, height] of [[320, 800], [320, 256], [1280, 800]]) {
  test(`the notice of a page that stays never covers the focus at ${width}x${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.emulateMedia({ reducedMotion: "reduce" });
    const api = await serve(page, owner);
    await page.goto("/configuracoes");
    await expect(page.getByRole("link", { name: /^Auditoria/ })).toBeVisible();
    // A form without the notice of its own, longer than the screen.
    await page.evaluate(() => {
      const form = document.createElement("form");
      for (let index = 1; index <= 30; index++) {
        const field = document.createElement("input");
        field.setAttribute("aria-label", `Campo ${index}`);
        field.style.cssText = "display:block;height:44px;margin-top:8px;width:100%";
        form.append(field);
      }
      document.querySelector("main")!.append(form);
    });
    await page.getByLabel("Campo 30").pressSequentially("texto");
    api.user = { ...outdated };
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    const notice = page.locator("[data-terms-notice]");
    await expect(notice.getByRole("link", { name: /^Ver e aceitar/ })).toHaveCount(1);
    if (height >= 600) await expect(notice).toBeInViewport({ ratio: 1 });
    await expectAccessible(page, width);
    await page.getByLabel("Campo 30").focus();
    for (let index = 29; index >= 1; index--) {
      await page.keyboard.press("Shift+Tab");
      const field = page.getByLabel(`Campo ${index}`, { exact: true });
      await expect(field).toBeFocused();
      const isFree = () =>
        field.evaluate((node) => {
          const { left, top, bottom, width } = node.getBoundingClientRect();
          return [top + 2, bottom - 2].every((y) => document.elementFromPoint(left + width / 2, y) === node);
        });
      await expect.poll(isFree, { message: `Campo ${index}` }).toBe(true);
    }
  });
}

test("a form open when the terms become required keeps what was typed", async ({ page }) => {
  const api = await serve(page, owner);
  const refused = { status: 403, json: { error: { code: "terms_outdated", message: "Erro", field: null } } };
  await page.goto("/clientes");
  await page.getByRole("button", { name: "Novo cliente" }).first().click();
  const name = page.getByRole("dialog").getByLabel("Nome", { exact: true });
  await name.fill("Bruno Exemplo");
  await page.getByRole("dialog").getByLabel("WhatsApp").fill("62999990000");
  api.user = outdated;
  await page.route(/\/api\/(contacts|labels|stages|finance|deals|follow-ups)/, (route) => route.fulfill(refused));
  await page.getByRole("dialog").getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByText("Nada foi salvo.")).toBeVisible();
  await expect(page.locator("[data-terms-refusal]")).toBeFocused();
  await expect(name).toHaveValue("Bruno Exemplo");
  await expect(page.getByRole("link", { name: /^Ver e aceitar/ })).toHaveCount(1);
  await expectAccessible(page, 1280);
  api.user = owner;
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.getByText("Aceite registrado.")).toBeVisible();
  await expect(name).toHaveValue("Bruno Exemplo");
});

const deal: components["schemas"]["DealDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000d1",
  version: 1,
  stage_id: "0193e0a0-0000-7000-8000-0000000000f1",
  property_title: "Apartamento Exemplo",
  value_cents: 35_000_000,
  fee: null,
  assignees: [],
  labels: [],
  is_link_unavailable: false,
  leads: [],
  erasure_request_ids: [],
  missing: { deal: ["fee"], contacts: [] },
  parties: [
    {
      contact_id: "0193e0a0-0000-7000-8000-0000000000b1",
      name: "Bia Exemplo",
      role: "buyer",
      whatsapp: "+5562999990000",
      is_main: true,
    },
  ],
  is_late: false,
  possible_duplicate: false,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-01T15:00:00Z",
};
const stages: components["schemas"]["StageDto"][] = [
  { id: deal.stage_id, kind: "documentation", name: "Documentação" },
  { id: "0193e0a0-0000-7000-8000-0000000000f2", kind: "closed", name: "Fechado" },
];

for (const width of [360, 1280]) {
  test(`closing a deal says only once that the terms changed at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    const closings: unknown[] = [];
    await page.route("**/api/**", (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path === `/api/deals/${deal.id}/close`) {
        closings.push(route.request().postDataJSON());
        return route.fulfill({
          status: 403,
          json: { error: { code: "terms_outdated", message: "Erro", field: null } },
        });
      }
      const data = path === `/api/deals/${deal.id}` ? deal : path === "/api/stages" ? stages : [];
      return route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: 0 } } });
    });
    const api = await serve(page, owner);
    await page.goto(`/negocios/${deal.id}`);
    await page.getByRole("button", { name: "Fechar negócio", exact: true }).click();
    const sheet = page.getByRole("dialog");
    const fee = sheet.getByLabel("Honorários em reais");
    await fee.fill("9.100,00");
    const link = page.getByRole("link", { name: /^Ver e aceitar/ });
    const notices = page.getByText(/Os Termos de uso mudaram\./).filter({ visible: true });

    api.user = outdated;
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(notices).toHaveCount(1);
    await expect(link).toHaveCount(1);

    await sheet.getByRole("button", { name: "Fechar negócio" }).click();
    await expect(sheet.getByText("Nada foi salvo.")).toBeVisible();
    await expect(page.locator("[data-terms-refusal]")).toBeFocused();
    await expect(notices).toHaveCount(1);
    await expect(link).toHaveCount(1);
    await expect(fee).toHaveValue("9.100,00");
    expect(closings).toHaveLength(1);
    await expectAccessible(page, width);
  });
}
