import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { openSecurityRow } from "./security-rows";
import { asAgency, expect, owner, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

type Schemas = components["schemas"];

const id = "0193e0a0-0000-7000-8000-0000000000a1";
const longName = "Caio Teste de Sobrenome Bastante Comprido ".repeat(3).trim();
const property = "Apartamento Exemplo ".repeat(8).trim();
const held: Schemas["SettledDealDto"] = {
  deal_id: "retido",
  property_title: property,
  customer_name: "Bia I.",
  is_seen: true,
  has_left: false,
  takes_commission: true,
  hold: { state: "in_progress", until: "2099-03-20", ended_on: null, reasons: ["proposal"] },
  in_agency: { can_open: true, has_assignee: false, waits_for_agency: false },
  commission: { id: "comissao", value: { amount_cents: 910_000 }, recorded_on: "2026-12-21", answer: null, answered_on: null },
  contest: null,
  contestable: null,
};
const lost: Schemas["SettledDealDto"] = {
  ...held,
  deal_id: "perdido",
  takes_commission: false,
  hold: null,
  commission: null,
  contestable: { reason: "lost", on: "2026-12-10" },
};
const contest = { contested_on: "2026-12-22", reason: "Eu levei a proposta. ".repeat(20), asked: null, answer: null, answered_on: null };
const mine: Schemas["MyDepartureDto"] = {
  id, agency_name: longName, left_on: "2026-12-20", was_removed: false, hold_days: 90, held_deals: 1, commissions_to_answer: 1, without_commission: 0, open_requests: 3, requests_until: "2099-01-02",
  customers_arrived: 0, customers_waiting: 0, documents_erased_customers: 0, documents_until_customers: 0, properties_arrived: 0, properties_total: 2, is_late: false, is_delivery_paused: false,
};
const theirs: Schemas["MemberDepartureDto"] = {
  id, member_name: longName, left_on: "2026-12-20", was_removed: true, ended_by_name: "Ana Exemplo", hold_days: 90, held_deals: 1, without_commission: 1, contests_to_answer: 1, deals_to_answer: 2,
};

const request: Schemas["CustomerRequestDto"] = {
  id: "esperando", kind: "erasure", customer_name: "Bia I.", note: null, recorded_on: "2026-12-21", answer_until: "2099-01-02",
  has_arrived: false, arrived_contact_id: null, answer: null, answered_on: null, contest_reason: null, block: null, document_kind: null,
  is_held: false, was_removed: false, was_applied: false, is_attached: false, contested_before: true, has_own_erasure_request: false, waits_for_rental: false,
};
const requests: Schemas["CustomerRequestDto"][] = [
  request,
  { ...request, id: "retido", customer_name: `${"Sobrenome".repeat(8)} T.`, is_held: true, is_attached: true, document_kind: "proof_of_income" },
  { ...request, id: "correcao", kind: "correction", answer_until: null, note: "O endereço. ".repeat(30) },
  { ...request, id: "contestado", customer_name: null, answer_until: null, answer: "contested", answered_on: "2026-12-22", contest_reason: "Ainda atendo. ".repeat(20) },
];

const broker = { departure_id: id, broker_name: longName, left_on: "2026-12-20", contact_id: "bia", recorded_on: "2026-12-21", is_copy_erased: false, waits_for_property_copy: false };
const brokerRequests: Schemas["BrokerRequestDto"][] = [
  { ...broker, id: "saiu", customer_name: `${"Sobrenome".repeat(8)} T.`, place: "left", kind: "erasure", is_late: true },
  { ...broker, id: "retido", customer_name: "Bia I.", place: "held", kind: "erasure", is_late: false },
  { ...broker, id: "removido", customer_name: "Davi T.", place: "removed", kind: "erasure", is_late: false },
  { ...broker, id: "corrigir", customer_name: "Eva E.", place: "held", kind: "correction", note: "O endereço. ".repeat(30), is_late: false },
  { ...broker, id: "apagada", customer_name: `${"Comprido".repeat(9)} B.`, place: "left", kind: "erasure", is_late: false, is_copy_erased: true },
];
const reminder: Schemas["OwnerNoticeDto"] = {
  id: "lembrete", kind: "customer_request", actor_id: null, about: null, is_seen: true, left_deal: false, waits_in_departures: false, occurred_at: "2026-12-26T12:00:00Z",
};

const properties: Schemas["DepartedPropertyDto"][] = [
  { code: "IM-0002", has_left: true },
  { code: "IM-0003", has_left: false },
];

const items: Schemas["ErasureItemsDto"] = {
  properties: [
    { id: "imovel", code: "IM-0002", title: "Casa".repeat(20), is_removed: false, has_left: false, has_other_owners: false },
    { id: "outro", code: "IM-0003", title: "Lote", is_removed: true, has_left: false, has_other_owners: true },
  ],
  erased_property_authorizations: [{ property_id: "imovel", code: "IM-0002", is_removed: false, has_left: false, count: 1, signed_files: 1, ids: ["autorizacao"] }],
  erased_rental_files: [],
  leaving_units: [],
  kept_property_authorizations: [],
  kept_property_files: [],
  kept_property_photos: [],
};

async function serve(page: Page) {
  await asAgency(page);
  const list = (data: unknown[]) => ({ data, meta: { page: 1, per_page: 20, total: data.length } });
  // Without them, the warning about the names arrives late and moves the list under the click.
  await page.route("**/api/members?*", (route) => route.fulfill({ json: list([]) }));
  await page.route("**/api/departures?*", (route) => route.fulfill({ json: list([mine]) }));
  await page.route(`**/api/departures/${id}`, (route) => route.fulfill({ json: { data: mine, deals: [held, lost], properties } }));
  await page.route(`**/api/departures/${id}/requests`, (route) => route.fulfill({ json: { data: requests } }));
  await page.route("**/api/departures/*/customers/search", (route) =>
    route.fulfill({ json: { data: [{ contact_id: "bia", name: `${"Sobrenome".repeat(8)} T.` }] } }),
  );
  await page.route("**/api/departures/*/customers/*/requests", (route) => route.fulfill({ status: 204 }));
  await page.route("**/api/contacts/*/erasure-items", (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: { data: items } });
    waiting = waiting.filter(({ contact_id }) => !route.request().url().includes(`/${contact_id}/`));
    return route.fulfill({ status: 204 });
  });
  let waiting = [
    { contact_id: "ficou", customer_name: longName, departure_id: id, broker_name: longName, left_on: "2026-12-20" },
    { contact_id: "apagado", customer_name: null, departure_id: id, broker_name: longName, left_on: "2026-12-20" },
  ] satisfies Schemas["ErasureToConfirmDto"][] as Schemas["ErasureToConfirmDto"][];
  await page.route("**/api/member-departures/erasures-to-confirm", (route) => route.fulfill({ json: { data: waiting } }));
  let open = brokerRequests;
  await page.route("**/api/erasure-requests?*", (route) => route.fulfill({ json: list([{ id: "aberto" }]) }));
  await page.route("**/api/broker-requests", (route) => route.fulfill({ json: { data: open } }));
  await page.route("**/api/owner-notices?*", (route) => {
    const isUnseen = new URL(route.request().url()).searchParams.has("unseen");
    const notices = [reminder, { ...reminder, id: "conferir", kind: "erasure_items", waits_in_departures: true }];
    const waiting_in_departures = { customer_requests: open.length, erasures_to_confirm: waiting.length, deals_to_answer: theirs.deals_to_answer };
    return route.fulfill({ json: { ...list(isUnseen ? [] : notices), waiting_in_departures } });
  });
  await page.route("**/api/broker-requests/*/answer", (route) => {
    open = open.filter(({ id }) => !route.request().url().includes(`/${id}/`));
    return route.fulfill({ status: 204 });
  });
  await page.route("**/api/member-departures/search", (route) =>
    route.fulfill({ json: { data: [{ departure_id: id, contact_id: "bia", broker_name: longName, left_on: "2026-12-20" }] } }),
  );
  await page.route("**/api/member-departures/*/customers/*/requests", (route) => route.fulfill({ status: 204 }));
  await page.route("**/api/member-departures?*", (route) => route.fulfill({ json: list([theirs]) }));
  let refusal: Pick<Schemas["ContestDto"], "answer" | "answered_on"> = { answer: null, answered_on: null };
  await page.route("**/api/member-departures/*/deals/*/contest-answer", (route) => {
    refusal = { answer: "refused", answered_on: "2026-12-26" };
    return route.fulfill({ status: 204 });
  });
  await page.route(`**/api/member-departures/${id}`, (route) =>
    route.fulfill({
      json: {
        data: theirs,
        deals: [
          { ...held, contest, in_agency: { ...held.in_agency!, waits_for_agency: true } },
          {
            ...lost,
            contest: { ...contest, reason: null, asked: { percentage: "2.5000" }, ...refusal },
            in_agency: { ...held.in_agency!, waits_for_agency: !refusal.answer },
          },
        ],
        properties,
      },
    }),
  );
}

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width}px ${colorScheme}`, () => {
      test.beforeEach(async ({ page }) => {
        await serve(page);
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      });

      test("the person reads their departure and contests a deal", async ({ page }) => {
        await page.goto("/configuracoes/seguranca/saidas");
        await expect(page.getByText("4 coisas esperando você")).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("link", { name: /^Ver saída de/ }).click();
        await page.getByRole("button", { name: "Comissão para responder: Bia I." }).click();
        await expect(page.getByRole("region", { name: "Negócios retidos" }).getByRole("heading", { level: 3 })).toBeFocused();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: /^Contestar e pedir comissão/ }).click();
        await page.getByRole("radio", { name: "Porcentagem dos honorários" }).click();
        await expect(page.getByLabel("Porcentagem", { exact: true })).toBeVisible();
        await expectAccessible(page, width);
      });

      test("what waits for an individual account, and what already arrived in it", async ({ page }) => {
        let isOwner = false;
        const agency = { id: "agencia", name: "Imobiliária Exemplo", kind: "agency" as const, role: "broker" as const };
        await page.route("**/api/me", (route) => {
          const workspaces = isOwner ? owner.workspaces : [agency];
          const workspace = { ...owner.workspace, id: isOwner ? owner.workspace!.id : agency.id };
          return route.fulfill({ json: { data: { ...owner, departures_enabled: true, workspaces, workspace } } });
        });
        let departure: Schemas["MyDepartureDto"] = {
          ...mine, customers_waiting: 12, documents_until: "2099-03-20", documents_until_customers: 5, is_late: true,
        };
        let rows: Schemas["MyDepartedPropertyDto"][] = properties.map((property) => ({ ...property, arrived_as: null }));
        await page.route("**/api/departures?*", (route) =>
          route.fulfill({ json: { data: [departure], meta: { page: 1, per_page: 20, total: 1 } } }),
        );
        await page.route(`**/api/departures/${id}`, (route) =>
          route.fulfill({ json: { data: departure, deals: [held], properties: rows } }),
        );
        await page.goto("/");
        await expect(page.getByText(/^12 clientes e 2 imóveis esperam por você\./)).toBeVisible();
        await expectAccessible(page, width);
        await page.goto(`/configuracoes/seguranca/saidas/${id}`);
        await expect(page.getByText("Para 5 deles, crie até o fim do dia 20/03/2099.")).toBeVisible();
        await expect(page.getByRole("link", { name: "Criar conta individual" })).toHaveCount(1);
        await expectAccessible(page, width);

        isOwner = true;
        departure = { ...mine, customers_arrived: 12, properties_arrived: 1 };
        rows = [{ ...rows[0], arrived_as: { property_id: "novo", code: "IM-0001" } }, rows[1]];
        await page.reload();
        await expect(page.getByText("Seus 12 clientes chegaram.")).toBeVisible();
        await expect(page.getByText("Chegou 1 de 2 imóveis. Você pode sair desta página.")).toBeVisible();
        await expect(page.getByRole("link", { name: "IM-0001" })).toBeVisible();
        await expectAccessible(page, width);
      });

      test("while the delivery is paused nothing is promised, and the requests keep their term", async ({ page }) => {
        // With the individual account, where they would arrive.
        await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, departures_enabled: true } } }));
        const departure = { ...mine, customers_arrived: 4, customers_waiting: 8, is_late: true, is_delivery_paused: true };
        await page.route(`**/api/departures/${id}`, (route) =>
          route.fulfill({
            json: { data: departure, deals: [held], properties: properties.map((property) => ({ ...property, arrived_as: null })) },
          }),
        );
        await page.goto(`/configuracoes/seguranca/saidas/${id}`);
        await expect(
          page.getByText(
            "A entrega está parada no momento. Se um cliente pedir para apagar os dados dele, o prazo para você responder continua valendo: sem resposta, os dados desse cliente são apagados quando nada mais obrigar a guardá-los.",
          ),
        ).toBeVisible();
        await expect(page.getByText("Chegaram 4 de 12 clientes. Você pode sair desta página.")).toBeVisible();
        await expect(page.getByRole("region", { name: "Negócios retidos" })).toContainText(
          "Enquanto a entrega está parada, a retenção não termina pelo prazo.",
        );
        await expect(page.getByText(/tentando de novo|imóvel chega depois|fotos chegam/)).toHaveCount(0);
        await expectAccessible(page, width);
      });

      test("the person answers the customers who asked", async ({ page }) => {
        await page.goto(`/configuracoes/seguranca/saidas/${id}`);
        await expect(page.getByRole("region", { name: "Pedidos de clientes" }).getByRole("listitem")).toHaveCount(4);
        await expectAccessible(page, width);
        await page.getByRole("button", { name: "Apagar dados: os dados de Bia I." }).click();
        await expect(page.getByLabel("Senha atual", { exact: true })).toBeVisible();
        await expectAccessible(page, width);
        await page.keyboard.press("Escape");
        await expect(page.getByRole("button", { name: "Apagar dados: os dados de Bia I." })).toBeFocused();
        await page.getByRole("button", { name: /^Contestar: um arquivo/ }).click();
        await expect(page.getByText(/já foi anexado\. A sua contestação fica registrada/)).toBeVisible();
        await expectAccessible(page, width);
      });

      test("who left passes on what a customer asked for", async ({ page }) => {
        await page.goto(`/configuracoes/seguranca/saidas/${id}`);
        await page.getByLabel("CPF, CNPJ ou WhatsApp inteiro").fill("529.982.247-25");
        await page.getByRole("button", { name: "Procurar" }).click();
        await page.getByRole("button", { name: /^Registrar pedido: / }).click();
        await page.getByRole("radio", { name: "Corrigir dados" }).click();
        await page.getByLabel("O que corrigir").fill("O endereço.");
        await expectAccessible(page, width);
        await page.getByRole("dialog").getByRole("button", { name: "Registrar pedido" }).click();
        await expect(page.getByText(/^Pedido enviado à imobiliária\./)).toBeFocused();
        expect(page.url()).not.toContain("529");
        await expectAccessible(page, width);
      });

      test("the agency answers what who left passed on", async ({ page }) => {
        await page.goto("/configuracoes/membros/saidas");
        await expect(page.getByText("Atrasado")).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: /^Apagar dados: pedido de Sobrenome/ }).click();
        await page.getByLabel("Senha atual", { exact: true }).fill("senha inventada");
        await expectAccessible(page, width);
        await page.getByRole("dialog").getByRole("button", { name: "Apagar dados" }).click();
        await expect(page.getByRole("heading", { name: "Pedidos de clientes" })).toBeFocused();
        await expect(page.getByText("Atrasado")).toHaveCount(0);
      });

      test("the reminder leads to the request whose copy the term erased", async ({ page }) => {
        await page.goto("/clientes/avisos");
        await page.getByRole("link", { name: "Ver pedidos de clientes" }).click();
        const row = page.getByRole("region", { name: "Pedidos de clientes" }).getByRole("listitem").filter({ hasText: "Comprido B." });
        await expect(row).toContainText("O cadastro deste cliente já foi apagado, porque o prazo acabou.");
        await expect(row.getByRole("link")).toHaveCount(0);
        await expectAccessible(page, width);
        await row.getByRole("button", { name: /^Apagar dados/ }).click();
        await expect(page.getByRole("dialog").getByText(/^O cadastro deste cliente já foi apagado, porque o prazo acabou\./)).toBeVisible();
        await page.getByLabel("Senha atual", { exact: true }).fill("senha inventada");
        await expectAccessible(page, width);
        const sent = page.waitForRequest("**/api/broker-requests/apagada/answer");
        await page.getByRole("dialog").getByRole("button", { name: "Apagar dados" }).click();
        expect((await sent).postDataJSON()).toEqual({
          answer: "done",
          current_password: "senha inventada",
          saw_held: false,
          erased_property_ids: ["imovel"],
          erased_authorization_ids: ["autorizacao"],
          erased_rental_file_ids: [],
          leaving_unit_ids: [],
          leaving_reservation_ids: [],
        });
        await expect(row).toHaveCount(0);
      });

      test("from the notice to erasing who left, with the copy still there and after the term", async ({ page }) => {
        await page.goto("/clientes/avisos");
        await expect(page.getByText("Cliente que saiu com um corretor")).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("link", { name: "Ver em Quem saiu" }).click();
        const list = page.getByRole("region", { name: "Esperam a sua conferência" });
        await expect(list.getByRole("listitem")).toHaveCount(2);
        await expectAccessible(page, width);
        for (const [name, effect] of [[/^Conferir: Caio Teste/, /^Ao confirmar, a cópia/], [/^Conferir: um cliente/, /^O cadastro deste cliente já foi apagado/]] as const) {
          await list.getByRole("button", { name }).click();
          const dialog = page.getByRole("dialog");
          await expect(dialog.getByText(effect)).toBeVisible();
          await dialog.getByLabel("Senha atual", { exact: true }).fill("senha inventada");
          await expectAccessible(page, width);
          const sent = page.waitForRequest((request) => request.method() === "POST" && request.url().endsWith("/erasure-items"));
          await dialog.getByRole("button", { name: "Confirmar e apagar" }).click();
          expect((await sent).postDataJSON()).toEqual({
            current_password: "senha inventada",
            erased_property_ids: ["imovel"],
            erased_authorization_ids: ["autorizacao"],
            erased_rental_file_ids: [],
            leaving_unit_ids: [],
            leaving_reservation_ids: [],
          });
          await expect(dialog).toHaveCount(0);
        }
        await expect(list).toHaveCount(0);
        await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
        await page.goto("/");
        // Every notice was seen: the requests still wait.
        const line = page.getByRole("region", { name: `Esperam por você em Quem saiu (${brokerRequests.length + theirs.deals_to_answer})` });
        await expect(line).toBeVisible();
        await expect(page.getByRole("region", { name: /^Avisos novos/ })).toHaveCount(0);
        await expectAccessible(page, width);
        await line.getByRole("link", { name: "Ver em Quem saiu" }).click();
        await expect(page.getByRole("heading", { name: "Pedidos de clientes" })).toBeVisible();
      });

      test("the agency records what a customer who left asked for", async ({ page }) => {
        await page.goto("/configuracoes/membros/saidas");
        await page.getByRole("button", { name: /^Procurar cliente que saiu/ }).click();
        await page.getByLabel("CPF, CNPJ ou WhatsApp inteiro").fill("62999990000");
        await page.getByLabel("Nome de quem está pedindo").fill("Bia Inventada");
        await page.getByRole("button", { name: "Procurar", exact: true }).click();
        await expect(page.getByText(/^Os dados foram para .* em 20\/12\/2026\.$/)).toBeVisible();
        expect(page.url()).not.toContain("62999");
        await expectAccessible(page, width);
        await page.getByRole("button", { name: /^Registrar pedido/ }).click();
        await page.getByRole("radio", { name: "Apagar dados" }).click();
        await expect(page.getByText(/^Mais de uma pessoa pode usar este número/)).toBeVisible();
        await expect(page.getByRole("dialog").getByRole("heading", { name: "Autorizações para anunciar" })).toBeVisible();
        await page.getByLabel("Senha atual", { exact: true }).fill("senha inventada");
        await expectAccessible(page, width);
        await page.getByRole("dialog").getByRole("button", { name: "Registrar e apagar" }).click();
        await expect(page.getByText("Pedido registrado. A cópia da imobiliária não depende da resposta do corretor: ele responde só sobre a cópia dele.")).toBeFocused();
        await expect(page.getByLabel("CPF, CNPJ ou WhatsApp inteiro")).toHaveValue("");
      });

      test("the agency reads who left and answers", async ({ page }) => {
        await page.goto("/configuracoes/membros/saidas");
        await expect(page.getByText("Contestação para responder")).toBeVisible();
        await expect(page.getByText("Esperam por você: 2")).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("link", { name: /^Ver saída de/ }).click();
        const waits = page.getByRole("region", { name: "Esperam por você" });
        await expect(waits).toContainText("O texto não foi guardado");
        await expectAccessible(page, width);
        // Answered, the last one goes to a closed group: it opens, and the focus follows.
        await waits.getByRole("button", { name: /^Recusar/ }).click();
        await page.getByRole("alertdialog").getByRole("button", { name: "Recusar" }).click();
        const over = page.getByRole("region", { name: /^(Outros negócios da imobiliária|Negócios que saíram com o corretor)$/ });
        await expect(over.getByRole("heading", { level: 3 })).toBeFocused();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: /^Alterar comissão/ }).click();
        await expect(page.getByRole("dialog", { name: "Alterar comissão" })).toBeVisible();
        await expectAccessible(page, width);
      });
    });
  }
}

const recordPath = `/configuracoes/membros/saidas/${id}`;

async function typeCommission(page: Page, value: string) {
  await page.getByRole("radio", { name: "Valor", exact: true }).click();
  await page.getByLabel("Valor em reais").fill(value);
}

test("an answer that is late leaves the sheet of another deal open, with what was typed", async ({ page }) => {
  await serve(page);
  const deals = [{ ...held, commission: null }, { ...held, deal_id: "outro", customer_name: "Davi T.", commission: null }];
  await page.route(`**/api/member-departures/${id}`, (route) => route.fulfill({ json: { data: theirs, deals, properties } }));
  let release = () => {};
  const waiting = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/deals/retido/commission", async (route) => {
    await waiting;
    await route.fulfill({ status: 204 });
  });
  await page.goto(recordPath);
  await page.getByRole("button", { name: "Registrar comissão: Bia I." }).click();
  await typeCommission(page, "100,00");
  const sent = page.waitForRequest("**/deals/retido/commission");
  await page.getByRole("button", { name: "Salvar" }).click();
  await sent;
  await page.getByRole("button", { name: "Cancelar" }).click();
  await page.getByRole("button", { name: "Descartar" }).click();
  await page.getByRole("button", { name: "Registrar comissão: Davi T." }).click();
  await typeCommission(page, "200,00");
  release();
  const notice = page.getByText("Comissão registrada.", { exact: true });
  await expect(notice).toBeVisible();
  // A sheet that closes stays for a moment: it is only sure to be open once the notice is gone.
  await expect(notice).toBeHidden({ timeout: 15_000 });
  await expect(page.getByRole("dialog", { name: "Registrar comissão" })).toBeVisible();
  await expect(page.getByLabel("Valor em reais")).toHaveValue("200,00");
});

test("a commission that another person recorded is shown first, and only the second save replaces it", async ({ page }) => {
  await serve(page);
  let commission: Schemas["SettledDealDto"]["commission"] = null;
  const sent: Schemas["RecordCommissionBody"][] = [];
  await page.route(`**/api/member-departures/${id}`, (route) =>
    route.fulfill({ json: { data: theirs, deals: [{ ...held, commission }], properties } }),
  );
  await page.route("**/deals/retido/commission", (route) => {
    const body: Schemas["RecordCommissionBody"] = route.request().postDataJSON();
    sent.push(body);
    if (body.replaces_id === commission?.id) return route.fulfill({ status: 204 });
    const message = "Outra pessoa mudou esta comissão. Confira antes de salvar.";
    return route.fulfill({ status: 409, json: { error: { code: "refused", field: null, message } } });
  });
  await page.goto(recordPath);
  await page.getByRole("button", { name: "Registrar comissão: Bia I." }).click();
  await typeCommission(page, "100,00");
  commission = { id: "outra", value: { amount_cents: 200_000 }, recorded_on: "2026-12-22", answer: null, answered_on: null };
  await page.getByRole("button", { name: "Salvar" }).click();
  const sheet = page.getByRole("dialog", { name: "Alterar comissão" });
  await expect(sheet.getByText(/^Agora ela é R\$\s2\.000,00 · esperando resposta\. Se você salvar, a sua entra no lugar\.$/)).toBeVisible();
  await expect(sheet.getByLabel("Valor em reais")).toHaveValue("100,00");
  const typed = { commission: { amount_cents: 10_000 } };
  expect(sent).toEqual([{ ...typed, replaces_id: null }]);
  await sheet.getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByText("Comissão registrada.", { exact: true })).toBeVisible();
  await expect(sheet).toBeHidden();
  expect(sent).toEqual([{ ...typed, replaces_id: null }, { ...typed, replaces_id: "outra" }]);
});

test("a tab that only opened Segurança keeps what is typed when somebody is anonymized", async ({ page }) => {
  await serve(page);
  await page.goto("/configuracoes/seguranca");
  await expect(page.getByText("Suas saídas")).toBeVisible();
  await openSecurityRow(page, "Senha");
  await page.getByRole("button", { name: "Alterar senha" }).click();
  const field = page.getByLabel("Senha atual");
  await field.fill("frase inventada");
  // The list is read again once the notice was heard.
  const heard = page.waitForResponse("**/api/departures?*");
  await page.evaluate(() =>
    new BroadcastChannel("customer-erasure").postMessage({ id: "0193e0a0-0000-7000-8000-0000000000c1", reason: "anonymized" }),
  );
  await heard;
  await expect(page.getByText("Suas saídas")).toBeVisible();
  await expect(field).toHaveValue("frase inventada");
});
