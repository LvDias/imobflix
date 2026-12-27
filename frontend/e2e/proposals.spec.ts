import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];
type Entry = Extract<Schemas["TimelineEntryDto"], { type: "record" }>;

const id = "0193e0a0-0000-7000-8000-0000000000d1";
const at = "2026-12-20T15:00:00Z";
const ana = { id: "0193e0a0-0000-7000-8000-00000000000a", name: "Ana Exemplo" };

async function serve(page: Page) {
  await page.clock.setFixedTime(new Date("2026-12-22T15:00:00Z"));
  const sent: { path: string; body: unknown }[] = [];
  let proposals: Entry[] = [];
  let deal: Schemas["DealDto"] = {
    id,
    version: 1,
    stage_id: "proposta",
    property_title: "Apartamento Exemplo no Residencial Inventado com Nome Comprido",
    property_use: "residential",
    value_cents: 50_000_000,
    assignees: [ana],
    labels: [],
    erasure_request_ids: [],
    is_link_unavailable: false,
    leads: [],
    parties: [{ contact_id: "bia", name: "Bia Inventada", role: "buyer", is_main: true, whatsapp: "+5562999990000" }],
    is_late: false,
    created_at: at,
    possible_duplicate: false,
    updated_at: at,
  };
  const user: Schemas["CurrentUserDto"] = { ...owner, proposals_enabled: true };
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const list = (data: unknown[]) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    if (request.method() !== "GET") {
      const body = request.postDataJSON();
      sent.push({ path: `${request.method()} ${url.pathname}`, body });
      if (path === `deals/${id}`) {
        deal = { ...deal, value_cents: body.value_cents, version: deal.version + 1 };
        return route.fulfill({ json: { data: { id, version: deal.version, stage_id: deal.stage_id } } });
      }
      const change = (changed: string, status: Schemas["ProposalStatusDto"]) => {
        proposals = proposals.map((entry) =>
          entry.id === changed && entry.proposal
            ? { ...entry, version: entry.version + 1, can_edit: status === "open", proposal: { ...entry.proposal, status } }
            : entry,
        );
      };
      if (path === "activities") {
        const { answers, ...proposal } = body.proposal;
        if (answers) change(answers.id, "countered");
        const entry: Entry = {
          id: `proposta-${proposals.length}`,
          type: "record",
          version: 1,
          kind: "proposal",
          author: ana.name,
          occurred_at: body.occurred_at,
          amount_cents: body.amount_cents,
          text: body.text,
          can_edit: true,
          proposal: { ...proposal, status: "open", answers_id: answers?.id ?? null },
        };
        proposals = [entry, ...proposals];
        return route.fulfill({ status: 201, json: { data: {} } });
      }
      change(path.split("/")[1] ?? "", body.status);
      return route.fulfill({ json: { data: {} } });
    }
    if (path === "me") return route.fulfill({ json: { data: user } });
    if (path === `deals/${id}`) return route.fulfill({ json: { data: deal } });
    if (path === `deals/${id}/timeline`) return list(url.searchParams.get("type") === "history" ? [] : proposals);
    if (path === "stages") return route.fulfill({ json: { data: [{ id: "proposta", name: "Proposta", kind: "open" }] } });
    if (path === "members") {
      return list([{ ...ana, email: null, role: "owner", finance_granted: false, is_current_user: true }]);
    }
    if ([`deals/${id}/checklist`, "labels", "contact-documents"].includes(path)) return route.fulfill({ json: { data: [] } });
    if (path === "follow-ups" || path === "contacts") return list([]);
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  return sent;
}

for (const [width, colorScheme] of [
  [360, "light"],
  [1280, "dark"],
] as const) {
  test(`a proposal is registered, countered and accepted by keyboard, at ${width}px`, async ({ page }) => {
    const sent = await serve(page);
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.goto(`/negocios/${id}`);
    const block = page.getByRole("region", { name: "Propostas", exact: true });
    const sheet = page.getByRole("dialog");
    const amount = sheet.getByLabel("Valor da proposta em reais");
    const save = () => sheet.getByRole("button", { name: "Salvar", exact: true }).press("Enter");

    await expect(block).toContainText("Nenhuma proposta registrada.");
    await block.getByRole("button", { name: "Registrar proposta" }).press("Enter");
    await expect(sheet).toHaveAccessibleName("Registrar proposta");
    await save();
    await expect(sheet.getByText("Diga quem fez a proposta.")).toBeVisible();
    await expectAccessible(page, width);
    await sheet.getByRole("radio", { name: "Comprador" }).press("Space");
    await amount.fill("480000");
    await sheet.getByLabel("Condições (opcional)").fill("Entrada de 20% e o resto financiado.");
    await sheet.getByLabel("Prazo para resposta (opcional)").fill("2027-01-10");
    await save();
    await expect(page.getByText("Proposta registrada.", { exact: true })).toBeVisible();
    await expect(block).toContainText("Proposta do comprador: R$ 480.000,00");
    await expect(block).toContainText("Aberta. Prazo: até 10/01/2027");
    await expectAccessible(page, width);

    await block.getByRole("button", { name: /^Registrar resposta/ }).press("Enter");
    await sheet.getByRole("radio", { name: "Teve contraproposta" }).press("Space");
    await amount.fill("490000");
    await expectAccessible(page, width);
    await save();
    await expect(block).toContainText("Contraproposta do proprietário: R$ 490.000,00");
    await expect(block.getByRole("button", { name: "Ver as outras (1)" })).toBeVisible();

    await block.getByRole("button", { name: /^Registrar resposta/ }).press("Enter");
    await sheet.getByRole("radio", { name: "Foi aceita" }).press("Space");
    await save();
    await expect(block).toContainText("O valor do negócio continua o mesmo: nada muda sozinho.");
    await expectAccessible(page, width);
    await block.getByRole("button", { name: /^Usar este valor no negócio/ }).press("Enter");
    await expect(page.getByText("Valor do negócio atualizado.")).toBeVisible();
    await expect(block).not.toContainText("nada muda sozinho");

    await block.getByRole("button", { name: /^Desfazer resposta/ }).press("Enter");
    await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer resposta" }).press("Enter");
    await expect(page.getByText("A proposta voltou a ficar aberta.")).toBeVisible();
    await expect(block).toContainText("Aberta");

    expect(sent).toEqual([
      {
        path: "POST /api/activities",
        body: expect.objectContaining({ amount_cents: 48_000_000, proposal: { made_by: "buyer", valid_until: "2027-01-10" } }),
      },
      {
        path: "POST /api/activities",
        body: expect.objectContaining({
          amount_cents: 49_000_000,
          proposal: { made_by: "owner", valid_until: null, answers: { id: "proposta-0", version: 1 } },
        }),
      },
      { path: "POST /api/activities/proposta-1/answer", body: expect.objectContaining({ version: 1, status: "accepted" }) },
      { path: `PATCH /api/deals/${id}`, body: { version: 1, value_cents: 49_000_000 } },
      { path: "POST /api/activities/proposta-1/answer", body: expect.objectContaining({ version: 2, status: "open" }) },
    ]);
  });
}
