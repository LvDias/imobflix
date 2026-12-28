import { useQuery } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { businessDate } from "@/components/shared/business-date";
import { Toaster } from "@/components/ui/sonner";
import type { Ending } from "@/features/customers/shared/components/stage-rules";
import { useRequestedSheet } from "@/features/customers/shared/components/use-requested-sheet";
import { drawFramesEarly, member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { ErasureWatch } from "@/features/customers/privacy/components/erasure-watch";
import { heldRequest } from "@/test/late-failure";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { server } from "@/test/server";
import { EndingSheet as ControlledSheet } from "./ending-sheet";
import { useEnding } from "./use-ending";

type Schemas = components["schemas"];

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }), usePathname: () => window.location.pathname }));
const replaceDocument = vi.hoisted(() => vi.fn());
vi.mock("@/lib/session", async (original) => ({ ...(await original<object>()), replaceDocument }));

const cpf = "529.982.247-25";
const whatsapp = "+5562999990000";
const bia = { contact_id: "bia", name: "Bia Inventada" };
const caio = { contact_id: "caio", name: "Caio Teste" };
const stages: Schemas["StageDto"][] = [
  { id: "novo", name: "Novo", kind: "new" },
  { id: "visita", name: "Visita", kind: "open" },
  { id: "fechado", name: "Fechado", kind: "closed" },
  { id: "perdido", name: "Perdido", kind: "lost" },
];
const card: Schemas["DealCardDto"] = {
  id: "negocio",
  version: 3,
  stage_id: "visita",
  customer: bia,
  property_title: "Apartamento Exemplo",
  value_cents: 35_000_000,
  labels: [],
  assignees: [],
  checklist: { done: 0, total: 0 },
  is_late: false,
  has_removed_floor_plan: false,
  possible_duplicate: false,
  updated_at: "2026-12-20T15:00:00Z",
};
const ready: Schemas["DealDto"] = {
  id: card.id,
  version: 4,
  stage_id: "visita",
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
    { ...bia, role: "buyer", whatsapp, is_main: true },
    { ...caio, role: "seller", whatsapp, is_main: false },
  ],
  is_late: false,
  possible_duplicate: false,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-01T15:00:00Z",
};
const contact = (id: string, name: string, more: Partial<Schemas["ContactDto"]> = {}): Schemas["ContactDto"] => ({
  id,
  version: 7,
  contact_type: "person",
  name,
  whatsapp,
  profiles: [],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  ...more,
});
const lacks = (...fields: Schemas["MissingPartyFieldDto"][]) => ({ ...bia, fields });
const refuse = (status: number, code = "error", field: string | null = null, message = "Erro") =>
  HttpResponse.json({ error: { code, field, message } }, { status });

let deal: Schemas["DealDto"];
let contacts: Schemas["ContactDto"][];
let sent: { path: string; body: unknown }[];
let answers: Record<string, () => Response | undefined>;
let onClose = vi.fn();
const everything = ["customer:read", "customer:write", "customer:document", "deal:close"];

function EndingSheet(props: Omit<React.ComponentProps<typeof ControlledSheet>, "open" | "onOpenChange">) {
  const [isOpen, setIsOpen] = useState(true);
  return <ControlledSheet {...props} open={isOpen} onOpenChange={setIsOpen} />;
}

function open(
  ending: Ending,
  stage = "fechado",
  permissions = everything,
  { shown = card, properties = false, developments = false, units = false }: { shown?: typeof card; properties?: boolean; developments?: boolean; units?: boolean } = {},
) {
  return renderSignedIn(
    <>
      <EndingSheet ending={ending} deal={shown} stage={stages.find(({ id }) => id === stage)!} onClose={onClose} />
      <Toaster />
    </>,
    permissions,
    "individual",
    properties,
    developments,
    false,
    undefined,
    undefined,
    undefined,
    units,
  );
}

const press = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));
async function fill(label: string, text: string) {
  const field = screen.getByLabelText(label);
  await userEvent.clear(field);
  await userEvent.click(field);
  await userEvent.paste(text);
}
const confirm = async () => userEvent.click(await screen.findByRole("button", { name: "Fechar negócio" }));

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  onClose = vi.fn();
  push.mockClear();
  replaceDocument.mockClear();
  deal = ready;
  contacts = [contact("bia", bia.name)];
  sent = [];
  answers = {};
  server.use(
    http.get("*/api/stages", () => HttpResponse.json({ data: stages })),
    http.get("*/api/deals/:id", () => answers.read?.() ?? HttpResponse.json({ data: deal })),
    http.get("*/api/contacts/:id", ({ params }) =>
      HttpResponse.json({ data: contacts.find(({ id }) => id === params.id) }),
    ),
    http.post("*/api/contacts/searches", () =>
      HttpResponse.json({ data: contacts.slice(1), meta: { page: 1, per_page: 1, total: 1 } }),
    ),
    http.get("*/api/contacts", () =>
      HttpResponse.json({ data: contacts, meta: { page: 1, per_page: 5, total: contacts.length } }),
    ),
    http.patch("*/api/contacts/:id", async ({ request, params }) => {
      sent.push({ path: `contacts/${params.id}`, body: await request.json() });
      const refusal = answers.contact?.();
      if (refusal) return refusal;
      deal = { ...deal, missing: { deal: [], contacts: deal.missing!.contacts.filter(({ contact_id }) => contact_id !== params.id) } };
      return HttpResponse.json({ data: contacts.find(({ id }) => id === params.id) });
    }),
    http.patch("*/api/deals/:id", async ({ request }) => {
      const body = (await request.json()) as Schemas["UpdateDealBody"];
      sent.push({ path: "parties", body });
      deal = {
        ...deal,
        version: deal.version + 1,
        missing: { deal: [], contacts: [] },
        parties: body.parties!.map((party) => ({ ...party, name: party.contact_id, whatsapp, is_main: false })),
      };
      return HttpResponse.json({ data: { id: deal.id, version: deal.version, stage_id: deal.stage_id } });
    }),
    http.post("*/api/deals/:id/:ending", async ({ request, params }) => {
      sent.push({ path: String(params.ending), body: await request.json() });
      return answers.end?.() ?? HttpResponse.json({ data: { id: deal.id, version: 9, stage_id: "x" } });
    }),
  );
  return () => vi.useRealTimers();
});

afterEach(() => void toast.dismiss());

describe("closing", () => {
  it("starts at the title and sends what was agreed, once, with the version it read", async () => {
    open("close");
    expect(await screen.findByRole("heading", { name: `Fechar negócio de ${bia.name}` })).toHaveFocus();
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em %", "2,6");
    await userEvent.tab();
    expect(screen.getByLabelText("Honorários em reais")).toHaveValue("9.100,00");
    await userEvent.dblClick(screen.getByRole("button", { name: "Fechar negócio" }));
    expect(await screen.findByText("Negócio fechado.")).toBeInTheDocument();
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(sent).toEqual([
      {
        path: "close",
        body: {
          version: 4,
          property_title: "Apartamento Exemplo",
          sale_value_cents: 35_000_000,
          fee: { percentage: "2.6" },
          closed_on: businessDate(),
          erasure_request_ids: [],
        },
      },
    ]);
  });

  it("names the owner of the property in the warning of a request only where there are properties", async () => {
    deal = { ...ready, erasure_request_ids: ["pedido"] };
    open("close");
    expect(await screen.findByText("Há um pedido para apagar os dados de quem participa deste negócio.")).toBeInTheDocument();
  });

  it("still names the owner of the property of the deal after properties were turned off", async () => {
    deal = { ...ready, erasure_request_ids: ["pedido"], is_link_unavailable: true };
    open("close");
    expect(await screen.findByText("Há um pedido para apagar os dados de quem participa deste negócio ou é proprietário do imóvel.")).toBeInTheDocument();
  });

  it("warns that closing keeps data someone asked to erase, and sends back only the requests it showed", async () => {
    deal = { ...ready, erasure_request_ids: ["pedido"] };
    open("close", undefined, undefined, { properties: true });
    const button = await screen.findByRole("button", { name: "Fechar negócio" });
    expect(await screen.findByText("Há um pedido para apagar os dados de quem participa deste negócio ou é proprietário do imóvel.")).toBeInTheDocument();
    expect(button).toHaveAccessibleDescription(/Fechar este negócio guarda os dados por 5 anos/);
    await fill("Honorários em %", "2,6");
    // Arrives after the page was read.
    deal = { ...deal, erasure_request_ids: ["pedido", "outro"] };
    await userEvent.click(button);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ path: "close", body: { erasure_request_ids: ["pedido"] } });
  });

  const toReview = "Negócio fechado. A comissão vai para o Financeiro, em Comissões, para você revisar.";

  it.each([
    ["Honorários em reais", "9.100"],
    ["Honorários em %", "2,6"],
  ])("leads who manages the finances to the commission, with %s", async (label, typed) => {
    const { client } = open("close", "fechado", [...everything, "finance:manage"]);
    client.setQueryData(["finance", "commissions", "to_review", 1], { data: [] });
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill(label, typed);
    await confirm();
    expect(await screen.findByText(toReview)).toBeInTheDocument();
    expect(client.getQueryState(["finance", "commissions", "to_review", 1])?.isInvalidated).toBe(false);
    await press("Ver comissões");
    expect(push).toHaveBeenCalledExactlyOnceWith("/financeiro/comissoes");
    expect(client.getQueryState(["finance", "commissions", "to_review", 1])?.isInvalidated).toBe(true);
  });

  it("keeps the notice of the commission for 10 seconds", async () => {
    const success = vi.spyOn(toast, "success");
    onTestFinished(() => success.mockRestore());
    open("close", "fechado", [...everything, "finance:manage"]);
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "9.100");
    await confirm();
    await waitFor(() => expect(success).toHaveBeenCalledWith(toReview, expect.objectContaining({ duration: 10_000 })));
  });

  it.each([
    ["a fee of zero in reais", "Honorários em reais", "0", [...everything, "finance:manage"]],
    ["a fee of zero in %", "Honorários em %", "0", [...everything, "finance:manage"]],
    ["no permission to manage the finances", "Honorários em reais", "9.100", [...everything, "finance:access"]],
  ])("says nothing about the commission with %s", async (_, label, typed, permissions) => {
    open("close", "fechado", permissions);
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill(label, typed);
    await confirm();
    expect(await screen.findByText("Negócio fechado.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ver comissões" })).not.toBeInTheDocument();
  });

  it("keeps what was typed while the check was loading, and fills in the rest", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    deal = { ...ready, property_title: "Título atual", fee: { typed: "percentage", percentage: "2.6000", amount_cents: 910_000 } };
    server.use(http.get("*/api/deals/:id", () => held.then(() => HttpResponse.json({ data: deal }))));
    open("close");
    await fill("Valor de venda em reais", "100.000");
    expect(screen.getByRole("button", { name: "Verificando…" })).toHaveAttribute("aria-disabled", "true");
    release();
    await waitFor(() => expect(screen.getByLabelText("Título do imóvel")).toHaveValue("Título atual"));
    expect(screen.getByLabelText("Título do imóvel")).toHaveAccessibleDescription(
      "Exemplo: Apartamento de 3 quartos, Setor Bueno. Não escreva nome de pessoa: este texto também aparece no Financeiro.",
    );
    expect(screen.getByLabelText("Valor de venda em reais")).toHaveValue("100.000");
    expect(screen.getByLabelText("Honorários em %")).toHaveValue("2,6");
    expect(screen.getByLabelText("Honorários em reais")).toHaveValue("2.600,00");
  });

  it("counts what is missing, sends nothing and goes to the first item", async () => {
    deal = { ...ready, missing: { deal: ["fee"], contacts: [lacks("document", "rg")] } };
    open("close");
    await screen.findByLabelText("CPF");
    expect(screen.getByText("Ainda não tem tudo? Volte quando tiver: o negócio continua aberto.")).toBeVisible();
    await confirm();
    expect(await screen.findByText("Faltam 3 itens para fechar.")).toBeInTheDocument();
    expect(screen.getByLabelText("Honorários em reais")).toHaveFocus();
    await fill("Honorários em reais", "0");
    await confirm();
    expect(await screen.findByText("Faltam 2 itens para fechar.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText("CPF")).toHaveFocus());
    expect(sent).toEqual([]);
  });

  it("says that something is missing, never what, to who came in only through the deal", async () => {
    const read = vi.fn();
    server.use(http.get("*/api/contacts/:id", () => void read()));
    deal = { ...ready, missing: { deal: [], contacts: [lacks("restricted")] } };
    open("close");
    const block = await screen.findByRole("region", { name: bia.name });
    expect(block).toHaveTextContent("Falta dado do cliente. Fale com quem o atende.");
    expect(screen.queryByText(/CPF|CNPJ|RG|Endereço|Complete os dados/)).not.toBeInTheDocument();
    await fill("Honorários em reais", "0");
    await confirm();
    expect(await screen.findByText("Falta 1 item para fechar.")).toBeInTheDocument();
    await waitFor(() => expect(within(block).getByRole("heading", { name: bia.name })).toHaveFocus());
    expect(sent).toEqual([]);
    expect(read).not.toHaveBeenCalled();
  });

  const leaves = (who: typeof bia): Schemas["DealDto"] => ({
    ...ready,
    parties: ready.parties.map((party) => (party.contact_id === who.contact_id ? { ...party, left_on: "2026-12-21" } : party)),
    missing: { deal: [], contacts: [{ ...who, fields: ["restricted"] }] },
  });

  it("does not send to remove the main customer who left, whom the API lets nobody replace", async () => {
    deal = leaves(bia);
    open("close");
    const block = await screen.findByRole("region", { name: bia.name });
    expect(block).toHaveTextContent(
      "O cliente principal saiu da imobiliária, e não dá para colocar outro no lugar dele. Para vender a outra pessoa, crie um negócio novo.",
    );
    expect(within(block).queryByRole("button")).not.toBeInTheDocument();
  });

  it("leads from the board to where who left is removed, and asks before losing what was typed", async () => {
    deal = leaves(caio);
    open("close");
    const block = await screen.findByRole("region", { name: caio.name });
    expect(block).toHaveTextContent("Este cliente saiu da imobiliária. Para fechar, remova-o do negócio em Participantes.");
    await fill("Honorários em reais", "9100");
    await press("Ver participantes");
    await press("Continuar editando");
    expect(screen.getByLabelText("Honorários em reais")).toHaveValue("9.100,00");
    expect(push).not.toHaveBeenCalled();
    await press("Ver participantes");
    await press("Descartar");
    await waitFor(() => expect(push).toHaveBeenCalledExactlyOnceWith("/negocios/negocio#participantes"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("goes nowhere when the sheet is closed after the person chose to stay", async () => {
    deal = leaves(caio);
    open("close");
    await screen.findByRole("region", { name: caio.name });
    await fill("Honorários em reais", "9100");
    await press("Ver participantes");
    await press("Continuar editando");
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(push).not.toHaveBeenCalled();
  });

  it("goes at once when nothing was typed", async () => {
    deal = leaves(caio);
    open("close");
    await screen.findByRole("region", { name: caio.name });
    await press("Ver participantes");
    await waitFor(() => expect(push).toHaveBeenCalledExactlyOnceWith("/negocios/negocio#participantes"));
  });

  it("reads the deal again when the button is pressed, for data that a colleague filled in", async () => {
    deal = { ...ready, missing: { deal: [], contacts: [lacks("restricted")] } };
    open("close");
    await screen.findByRole("region", { name: bia.name });
    await fill("Honorários em reais", "9100");
    deal = { ...ready, missing: { deal: [], contacts: [] } };
    await confirm();
    await waitFor(() => expect(screen.queryByRole("region", { name: bia.name })).not.toBeInTheDocument());
    expect(screen.queryByText("Falta 1 item para fechar.")).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Fechar negócio" })).toHaveFocus());
    expect(screen.getByLabelText("Honorários em reais")).toHaveValue("9.100,00");
    expect(sent).toEqual([]);
    await confirm();
    expect(await screen.findByText("Negócio fechado.")).toBeInTheDocument();
  });

  it("saves only the missing fields on the record of the person, apart from the closing", async () => {
    drawFramesEarly();
    contacts = [contact("bia", bia.name, { zip_code: "74000000", street: "Rua Inventada", number: "10", district: "Centro", state: "GO" })];
    deal = { ...ready, missing: { deal: [], contacts: [lacks("document", "rg", "address")] } };
    open("close");
    await fill("Título do imóvel", "Casa Exemplo");
    await screen.findByLabelText("CPF");
    expect(screen.queryByLabelText("Rua")).not.toBeInTheDocument();
    await fill("CPF", cpf);
    await fill("RG", "1234567");
    await fill("Órgão emissor", "SSP-GO");
    // Only of the state on the record, and there is one with this name in many.
    await fill("Cidade", "Bom Jesus");
    await waitFor(() => expect(screen.getAllByRole("option").map((option) => option.textContent?.trim())).toEqual(["Bom Jesus de Goiás"]));
    await fill("Cidade", "Goiânia");
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByText(`${bia.name}: dados completos`)).toBeInTheDocument();
    expect(sent).toEqual([
      {
        path: "contacts/bia",
        body: { version: 7, document: { type: "cpf", value: cpf }, rg: "1234567", rg_issuer: "SSP-GO", city: "Goiânia" },
      },
    ]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Fechar negócio" })).toHaveFocus());
    expect(screen.getByLabelText("Título do imóvel")).toHaveValue("Casa Exemplo");
  });

  it("says that the data of a person was typed but not saved", async () => {
    deal = { ...ready, missing: { deal: [], contacts: [lacks("rg")] } };
    open("close");
    await screen.findByLabelText("RG");
    await fill("Honorários em reais", "0");
    await fill("RG", "1234567");
    await confirm();
    const text = `Salve os dados de ${bia.name} para fechar o negócio.`;
    const save = screen.getByRole("button", { name: `Salvar dados de ${bia.name}` });
    await waitFor(() => expect(save).toHaveFocus());
    expect(save).toHaveAccessibleDescription(text);
    expect(sent).toEqual([]);
    await userEvent.click(save);
    expect(await screen.findByText(`${bia.name}: dados completos`)).toBeInTheDocument();
    expect(screen.queryByText(text)).not.toBeInTheDocument();
  });

  it("asks before discarding what was typed for a person", async () => {
    deal = { ...ready, missing: { deal: [], contacts: [lacks("rg")] } };
    open("close");
    await userEvent.type(await screen.findByLabelText("RG"), "12");
    await userEvent.keyboard("{Escape}");
    expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("offers who already has the CPF, and swaps the participant", async () => {
    contacts.push(contact("duda", "Duda Exemplo"));
    deal = { ...ready, missing: { deal: [], contacts: [lacks("document")] } };
    answers.contact = () => refuse(422, "validation", "document", "Este documento já está em outro cadastro.");
    open("close");
    await screen.findByLabelText("CPF");
    await fill("CPF", cpf);
    await press(`Salvar dados de ${bia.name}`);
    expect(await screen.findByText("Este CPF já está em outro cadastro: Duda Exemplo.")).toBeInTheDocument();
    await press("Usar Duda Exemplo neste negócio");
    await waitFor(() => expect(screen.queryByLabelText("CPF")).not.toBeInTheDocument());
    expect(sent.at(-1)).toEqual({
      path: "parties",
      body: { version: 4, parties: [{ contact_id: "duda", role: "buyer" }, { contact_id: "caio", role: "seller" }] },
    });
    await fill("Honorários em reais", "0");
    await confirm();
    await waitFor(() => expect(sent.at(-1)).toMatchObject({ path: "close", body: { version: 5 } }));
  });

  it("waits for the changed deal before it says what is missing", async () => {
    contacts.push(contact("duda", "Duda Exemplo"));
    deal = { ...ready, missing: { deal: [], contacts: [lacks("document")] } };
    answers.contact = () => refuse(422, "validation", "document", "Este documento já está em outro cadastro.");
    open("close");
    await screen.findByLabelText("CPF");
    await fill("Honorários em reais", "0");
    await fill("CPF", cpf);
    await press(`Salvar dados de ${bia.name}`);
    await screen.findByText("Este CPF já está em outro cadastro: Duda Exemplo.");
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(http.get("*/api/deals/:id", () => held.then(() => HttpResponse.json({ data: deal }))));
    await press("Usar Duda Exemplo neste negócio");
    await waitFor(() => expect(sent.at(-1)?.path).toBe("parties"));
    await press(/^(Verificando…|Fechar negócio)$/);
    expect(screen.queryByText(/para fechar\.$/)).not.toBeInTheDocument();
    expect(screen.queryByText(/^Salve os dados/)).not.toBeInTheDocument();
    release();
    await confirm();
    await waitFor(() => expect(sent.at(-1)).toMatchObject({ path: "close", body: { version: 5 } }));
  });

  it("counts again what is missing when the deal is read again", async () => {
    deal = { ...ready, missing: { deal: [], contacts: [lacks("document")] } };
    const { client } = open("close");
    await screen.findByLabelText("CPF");
    await fill("Honorários em reais", "0");
    await confirm();
    expect(await screen.findByText("Falta 1 item para fechar.")).toBeInTheDocument();
    deal = { ...deal, missing: { deal: [], contacts: [] } };
    await act(() => client.invalidateQueries({ queryKey: ["customers", "deal"] }));
    await waitFor(() => expect(screen.queryByText("Falta 1 item para fechar.")).not.toBeInTheDocument());
  });

  it("leaves the focus where the person went while the swap was finishing", async () => {
    contacts.push(contact("duda", "Duda Exemplo"));
    deal = { ...ready, missing: { deal: [], contacts: [lacks("document")] } };
    answers.contact = () => refuse(422, "validation", "document", "Este documento já está em outro cadastro.");
    open("close");
    await screen.findByLabelText("CPF");
    await fill("CPF", cpf);
    await press(`Salvar dados de ${bia.name}`);
    await screen.findByText("Este CPF já está em outro cadastro: Duda Exemplo.");
    const frames: (() => void)[] = [];
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => frames.push(callback));
    await press("Usar Duda Exemplo neste negócio");
    expect(await screen.findByText("Duda Exemplo agora participa do negócio.")).toBeInTheDocument();
    const fee = screen.getByLabelText("Honorários em reais");
    await userEvent.click(fee);
    act(() => {
      while (frames.length > 0) frames.shift()?.();
    });
    vi.unstubAllGlobals();
    expect(fee).toHaveFocus();
    await userEvent.paste("0");
    await confirm();
    await waitFor(() => expect(sent.at(-1)).toMatchObject({ path: "close", body: { version: 5 } }));
  });

  it("leaves the focus on the field of another buyer while the first one is saved", async () => {
    contacts.push(contact("caio", caio.name));
    deal = {
      ...ready,
      parties: ready.parties.map((party) => ({ ...party, role: "buyer" })),
      missing: { deal: [], contacts: [lacks("document"), { ...caio, fields: ["rg"] }] },
    };
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.patch("*/api/contacts/:id", async () => {
        await held;
        deal = { ...deal, missing: { deal: [], contacts: [{ ...caio, fields: ["rg"] }] } };
        return HttpResponse.json({ data: contacts[0] });
      }),
    );
    open("close");
    await screen.findByLabelText("CPF");
    const rg = await screen.findByLabelText("RG");
    await fill("CPF", cpf);
    await press(`Salvar dados de ${bia.name}`);
    await userEvent.type(rg, "123");
    release();
    expect(await screen.findByText(`${bia.name}: dados completos`)).toBeInTheDocument();
    await act(() => new Promise((resolve) => requestAnimationFrame(resolve)));
    await userEvent.keyboard("4567");
    expect(rg).toHaveValue("1234567");
  });

  it("goes to the person who came in and still lacks something", async () => {
    contacts.push(contact("duda", "Duda Exemplo"));
    deal = { ...ready, missing: { deal: [], contacts: [lacks("document")] } };
    answers.contact = () => refuse(422, "validation", "document", "Este documento já está em outro cadastro.");
    server.use(
      http.patch("*/api/deals/:id", () => {
        const [main, seller] = ready.parties;
        const duda = { contact_id: "duda", name: "Duda Exemplo" };
        deal = {
          ...deal,
          version: 5,
          parties: [{ ...main!, ...duda }, seller!],
          missing: { deal: [], contacts: [{ ...duda, fields: ["rg"] }] },
        };
        return HttpResponse.json({ data: { id: deal.id, version: 5, stage_id: deal.stage_id } });
      }),
    );
    open("close");
    await screen.findByLabelText("CPF");
    await fill("CPF", cpf);
    await press(`Salvar dados de ${bia.name}`);
    await screen.findByText("Este CPF já está em outro cadastro: Duda Exemplo.");
    drawFramesEarly();
    await press("Usar Duda Exemplo neste negócio");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Duda Exemplo" })).toHaveFocus());
  });

  it("goes to the person the API says is incomplete", async () => {
    drawFramesEarly();
    deal = { ...ready, missing: { deal: [], contacts: [] } };
    const missing = { deal: [], contacts: [lacks("rg")] };
    answers.end = () =>
      HttpResponse.json({ error: { code: "missing_to_close", message: "Faltam dados.", field: null, missing } }, { status: 422 });
    open("close");
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "0");
    await confirm();
    await waitFor(() => expect(screen.getByRole("heading", { name: bia.name })).toHaveFocus());
  });

  it("adds a buyer to a deal without one", async () => {
    contacts = [contact("duda", "Duda Exemplo")];
    deal = { ...ready, parties: ready.parties.slice(1), missing: { deal: ["buyer"], contacts: [] } };
    open("close");
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar comprador" }));
    await waitFor(() => expect(screen.getByLabelText("Buscar cliente")).toHaveFocus());
    await userEvent.paste("Duda");
    await userEvent.click(await screen.findByRole("button", { name: /^Duda Exemplo/ }));
    await waitFor(() => expect(screen.queryByText("Este negócio não tem comprador.")).not.toBeInTheDocument());
    expect(sent[0]).toEqual({
      path: "parties",
      body: { version: 4, parties: [{ contact_id: "caio", role: "seller" }, { contact_id: "duda", role: "buyer" }] },
    });
  });

  it("draws the list of the API when something changed meanwhile", async () => {
    answers.end = () =>
      HttpResponse.json(
        { error: { code: "closing_incomplete", message: "Falta", missing: { deal: [], contacts: [lacks("rg")] } } },
        { status: 422 },
      );
    open("close");
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "0");
    await confirm();
    expect(await screen.findByText("Falta 1 item para fechar.")).toBeInTheDocument();
    expect(await screen.findByLabelText("RG")).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("stays open on a failure, and reloads after a conflict", async () => {
    answers.end = () => refuse(500);
    open("close");
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "0");
    await confirm();
    expect(await screen.findByText("Não deu para confirmar se o negócio foi fechado. Confira o negócio antes de repetir.")).toBeInTheDocument();
    answers.end = () => refuse(409, "conflict");
    await confirm();
    expect(await screen.findByText("Este negócio mudou em outro lugar.")).toBeInTheDocument();
    deal = { ...ready, version: 5, property_title: "Outro título" };
    await press("Recarregar");
    await waitFor(() => expect(screen.getByLabelText("Título do imóvel")).toHaveValue("Outro título"));
    expect(screen.queryByText("Este negócio mudou em outro lugar.")).not.toBeInTheDocument();
  });

  it("closes the sheet when the reload shows that the deal is already closed", async () => {
    answers.end = () => refuse(409, "conflict");
    open("close");
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "0");
    await confirm();
    deal = { ...ready, stage_id: "fechado", closed_on: "2026-12-22", missing: null };
    await userEvent.click(await screen.findByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });

  it("goes back with the reason when closing is not allowed", async () => {
    answers.end = () => refuse(403, "forbidden");
    open("close");
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "0");
    await confirm();
    expect(await screen.findByText("Só quem cuida do fechamento pode fechar negócios. Peça ao titular da conta.")).toBeInTheDocument();
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });

  it("says so when a request fails after the sheet was cancelled", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(http.post("*/api/deals/:id/close", () => held.then(() => refuse(500))));
    open("close");
    await screen.findByRole("button", { name: "Fechar negócio" });
    await userEvent.click(screen.getByLabelText("Honorários em reais"));
    await userEvent.paste("0");
    await confirm();
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    release();
    expect(await screen.findByText(/^Não deu para confirmar se o negócio foi fechado/)).toBeInTheDocument();
  });

  it("does not leave the name of the customer in the notice when the access ends after a lost answer", async () => {
    answers.end = () => refuse(500);
    const { client } = open("close");
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "0");
    await confirm();
    await screen.findByRole("alert");
    answers.read = () => refuse(404, "not_found");
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal", card.id] }));
    const said =
      "Este negócio não está mais disponível. O envio de “Fechar negócio” pode ter sido salvo. Confira antes de repetir.";
    expect(await screen.findByText(said)).toBeInTheDocument();
    for (const notice of document.querySelectorAll("[data-sonner-toast]")) expect(notice).not.toHaveTextContent(bia.name);
  });

  it("says that the deal was not closed when someone changed it before a request left behind", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(http.post("*/api/deals/:id/close", () => held.then(() => refuse(409, "conflict"))));
    open("close");
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "0");
    await confirm();
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    release();
    expect(await screen.findByText("O negócio não foi fechado: ele mudou em outro lugar antes.")).toBeInTheDocument();
  });

  it("keeps the CPF being typed when someone else completes the address", async () => {
    deal = { ...ready, missing: { deal: [], contacts: [lacks("document", "address"), { ...caio, fields: ["rg"] }] } };
    contacts.push(contact("caio", caio.name));
    open("close");
    await waitFor(() => expect(screen.getAllByRole("button", { name: /^Salvar dados/ })).toHaveLength(2));
    await fill("CPF", cpf);
    await fill("CEP", "74");
    server.use(
      http.patch("*/api/contacts/caio", () => {
        deal = { ...deal, missing: { deal: [], contacts: [lacks("document")] } };
        return HttpResponse.json({ data: contacts[1] });
      }),
    );
    await fill("RG", "1234567");
    await press(`Salvar dados de ${caio.name}`);
    expect(await screen.findByText(`${caio.name}: dados completos`)).toBeInTheDocument();
    expect(screen.queryByLabelText("Rua")).not.toBeInTheDocument();
    expect(screen.getByLabelText("CPF")).toHaveValue(cpf);
    await press(`Salvar dados de ${bia.name}`);
    expect(await screen.findByText(`${bia.name}: dados completos`)).toBeInTheDocument();
    expect(sent).toEqual([{ path: "contacts/bia", body: { version: 7, document: { type: "cpf", value: cpf } } }]);
  });

  it("offers to check again when the check fails", async () => {
    answers.read = () => refuse(500);
    open("close");
    expect(await screen.findByText("Não foi possível verificar o que falta.")).toBeInTheDocument();
    answers = {};
    await press("Tentar novamente");
    await waitFor(() => expect(screen.queryByText("Não foi possível verificar o que falta.")).not.toBeInTheDocument());
  });

  it("says who can fill in the documents to someone without access", async () => {
    deal = { ...ready, missing: { deal: [], contacts: [lacks("document", "rg")] } };
    open("close", "fechado", ["customer:read", "customer:write", "deal:close"]);
    expect(await screen.findByText("Peça a quem tem acesso aos documentos.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Salvar dados/ })).not.toBeInTheDocument();
  });

  it("leaves the CPF to who brought the customer, and still takes the RG", async () => {
    serveMembers([member("ana", "Ana Exemplo", true), member("caio", "Caio Teste")]);
    const origin = { ownership: "broker" as const, owner_id: "caio", assignee_id: "ana", changed_by_others: [], repeated: [] };
    contacts = [contact("bia", bia.name, { origin })];
    deal = { ...ready, missing: { deal: [], contacts: [lacks("document", "rg")] } };
    open("close");
    expect(
      await screen.findByText("Só quem trouxe o cliente, o titular ou um administrador preenche o CPF ou CNPJ."),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText("CPF")).not.toBeInTheDocument();
    expect(screen.getByLabelText("RG")).toBeInTheDocument();
  });
});

it("sends nothing more once it has finished", async () => {
  let ending!: ReturnType<typeof useEnding>;
  const rootRef = { current: null };
  const onFinished = vi.fn();
  function Probe() {
    const current = useEnding({ dealId: "negocio", undone: "Nada mudou", rootRef, onFinished, onUnsure: vi.fn() });
    useEffect(() => {
      ending = current;
    });
    return null;
  }
  renderSignedIn(<Probe />);
  await act(() => ending.finish("Pronto."));
  const request = vi.fn(() => Promise.resolve({}));
  await act(() => ending.attempt(request));
  expect(request).not.toHaveBeenCalled();
  expect(onFinished).toHaveBeenCalledOnce();
});

describe("a held deal", () => {
  const hold = { until: "2027-01-10", broker_name: "Davi Teste", customer_leaves: true, deal_leaves: true, leaves_outside_deal: false, property_leaves: false, leaving_contact_ids: ["bia"] };
  const changed = "O que sai da imobiliária mudou. Confira e confirme de novo.";
  const openHeld = (ending: Ending) => open(ending, ending === "lose" ? "perdido" : "fechado", everything, { shown: { ...card, held_until: hold.until } });
  const lose = async () => userEvent.click(await screen.findByRole("button", { name: "Marcar como perdido" }));
  const lost = { version: 4, reason: "price" };

  it.each([
    [
      "the customer and the deal",
      {},
      "Ao marcar como perdido, o cliente e o negócio saem da imobiliária na hora e são entregues a Davi Teste. Não dá para desfazer.",
      { confirms_customer_leaves: true, confirms_deal_leaves: true },
      "Negócio marcado como perdido. O cliente foi entregue ao corretor.",
    ],
    [
      "only the deal, of a broker without a name",
      { broker_name: null, customer_leaves: false, leaving_contact_ids: [] },
      "Ao marcar como perdido, o negócio sai da imobiliária na hora e é entregue ao corretor. O cliente continua, por causa de outro negócio retido. Não dá para desfazer.",
      { confirms_deal_leaves: true },
      "Negócio marcado como perdido e entregue ao corretor. O cliente continua na imobiliária.",
    ],
    [
      "only another person",
      { deal_leaves: false, leaving_contact_ids: ["caio"] },
      "Ao marcar como perdido, Caio Teste sai da imobiliária na hora e é entregue a Davi Teste. O negócio continua. Não dá para desfazer.",
      { confirms_customer_leaves: true },
      "Negócio marcado como perdido. Caio Teste foi entregue ao corretor.",
    ],
    [
      "another person and someone out of the deal",
      { deal_leaves: false, leaving_contact_ids: ["caio"], leaves_outside_deal: true },
      "Ao marcar como perdido, Caio Teste e também um cliente do corretor que não está neste negócio saem da imobiliária na hora e são entregues a Davi Teste. O negócio continua. Não dá para desfazer.",
      { confirms_customer_leaves: true },
      "Negócio marcado como perdido. Caio Teste e também um cliente do corretor que não está neste negócio foram entregues ao corretor.",
    ],
    [
      "the deal and only someone out of it",
      { leaving_contact_ids: [], leaves_outside_deal: true },
      "Ao marcar como perdido, o negócio e também um cliente do corretor que não está neste negócio saem da imobiliária na hora e são entregues a Davi Teste. Bia Inventada continua na imobiliária. Não dá para desfazer.",
      { confirms_customer_leaves: true, confirms_deal_leaves: true },
      "Negócio marcado como perdido. Um cliente do corretor que não está neste negócio foi entregue ao corretor.",
    ],
    [
      "the customer, the deal and a property",
      { property_leaves: true },
      "Ao marcar como perdido, o cliente e o negócio saem da imobiliária na hora e são entregues a Davi Teste. Um imóvel do corretor também sai da imobiliária. Não dá para desfazer.",
      { confirms_customer_leaves: true, confirms_deal_leaves: true, confirms_property_leaves: true },
      "Negócio marcado como perdido. O cliente foi entregue ao corretor. Um imóvel do corretor também saiu da imobiliária.",
    ],
    [
      "only a property",
      { customer_leaves: false, deal_leaves: false, leaving_contact_ids: [], property_leaves: true },
      "Ao marcar como perdido, um imóvel do corretor também sai da imobiliária na hora. O negócio e o cliente continuam. Não dá para desfazer.",
      { confirms_property_leaves: true },
      "Negócio marcado como perdido. Um imóvel do corretor também saiu da imobiliária.",
    ],
  ])("says that %s leave before losing, and confirms only that", async (_, change, warning, confirms, done) => {
    deal = { ...ready, hold: { ...hold, ...change } };
    openHeld("lose");
    expect(await screen.findByRole("note")).toHaveTextContent(warning);
    const button = screen.getByRole("button", { name: "Marcar como perdido" });
    expect(button).toHaveAccessibleDescription(warning);
    expect(Boolean(screen.queryByText(/Você pode voltar com ele/))).toBe(!deal.hold!.deal_leaves);
    await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
    await userEvent.click(button);
    // A page that read a customer or a property that left is replaced whole, so that nothing of them stays in memory.
    const takesData = deal.hold!.customer_leaves || deal.hold!.property_leaves;
    if (takesData) await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", done));
    else expect(await screen.findByText(done)).toBeInTheDocument();
    expect(sent).toEqual([{ path: "lose", body: { ...lost, ...confirms } }]);
    if (!takesData) await waitFor(() => expect(onClose).toHaveBeenCalledWith(true));
  });

  it("does not let it be lost before reading what leaves", async () => {
    answers.read = () => refuse(500);
    openHeld("lose");
    expect(await screen.findByText("Não foi possível ver o que sai da imobiliária.", {}, { timeout: 8000 })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
    answers = {};
    deal = { ...ready, hold };
    await lose();
    expect(await screen.findByRole("note")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("asks again when something starts to leave with the sheet open, and keeps what was chosen", async () => {
    open("lose", "perdido");
    await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
    answers.end = () => {
      deal = { ...ready, hold };
      answers = {};
      return refuse(422, "validation", "confirms_customer_leaves", "O cliente sai da imobiliária.");
    };
    await lose();
    await waitFor(() => expect(screen.getByText(changed).closest("[tabindex='-1']")).toHaveFocus());
    expect(screen.getByRole("radio", { name: "Preço" })).toBeChecked();
    expect(sent).toEqual([{ path: "lose", body: { ...lost, version: 3 } }]);
    await lose();
    await waitFor(() =>
      expect(sent[1]).toEqual({ path: "lose", body: { ...lost, confirms_customer_leaves: true, confirms_deal_leaves: true } }),
    );
  });

  it("tells the page when the deal left after the sheet was closed", async () => {
    deal = { ...ready, hold: { ...hold, customer_leaves: false, leaving_contact_ids: [] } };
    let release = () => {};
    const waiting = new Promise<void>((resolve) => (release = resolve));
    server.use(http.post("*/api/deals/:id/lose", () => waiting.then(() => HttpResponse.json({ data: { id: deal.id, version: 9, stage_id: "x" } }))));
    const onLeft = vi.fn();
    renderSignedIn(
      <EndingSheet ending="lose" deal={{ ...card, held_until: hold.until }} stage={stages[3]!} onClose={onClose} onLeft={onLeft} />,
      everything,
    );
    await screen.findByRole("note");
    await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
    await lose();
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(onClose).toHaveBeenCalledWith(false));
    expect(onLeft).not.toHaveBeenCalled();
    release();
    await waitFor(() => expect(onLeft).toHaveBeenCalledOnce());
    expect(onClose).toHaveBeenCalledOnce();
  });

  it.each(["lose", "close"] as const)("asks for a new click when a read changes what leaves (%s)", async (ending) => {
    deal = { ...ready, hold: { ...hold, leaving_contact_ids: ["caio"] } };
    const { client } = openHeld(ending);
    expect(await screen.findByRole("note")).toHaveTextContent(/Caio Teste/);
    expect(screen.queryByText(changed)).not.toBeInTheDocument();
    deal = { ...deal, hold };
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal"] }));
    await waitFor(() => expect(screen.getByText(changed).closest("[tabindex='-1']")).toHaveFocus());
    expect(screen.getByRole("note")).not.toHaveTextContent(/Caio Teste/);
    expect(sent).toEqual([]);
  });

  it("goes from the page of a deal that left to the list, and tells the other tabs by id", async () => {
    window.history.replaceState(null, "", `/negocios/${card.id}`);
    onTestFinished(() => window.history.replaceState(null, "", "/"));
    const otherTab = new BroadcastChannel("customer-erasure");
    onTestFinished(() => otherTab.close());
    const heard: unknown[] = [];
    otherTab.onmessage = ({ data }) => heard.push(data);
    deal = { ...ready, hold };
    openHeld("lose");
    await screen.findByRole("note");
    await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
    await lose();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/negocios", expect.any(String)));
    expect(window.dispatchEvent(new Event("beforeunload", { cancelable: true }))).toBe(true);
    await waitFor(() =>
      expect(heard).toEqual([
        { id: "bia", reason: "delivered" },
        { id: card.id, reason: "delivered" },
      ]),
    );
  });

  it.each([
    ["replaces the page of the deal", "/negocios/0193e0a0-0000-7000-8000-0000000000d1", "/negocios"],
    ["reloads the page where the person is now, because this tab read the deal", "/agenda", "/agenda"],
  ])("%s when a customer left after the sheet was closed", async (_, path, goes) => {
    window.history.replaceState(null, "", path);
    onTestFinished(() => window.history.replaceState(null, "", "/"));
    const id = "0193e0a0-0000-7000-8000-0000000000d1";
    deal = { ...ready, id, hold };
    let release = () => {};
    const waiting = new Promise<void>((resolve) => (release = resolve));
    const heard = vi.fn();
    const otherTab = new BroadcastChannel("customer-erasure");
    onTestFinished(() => otherTab.close());
    otherTab.onmessage = heard;
    server.use(http.post("*/api/deals/:id/lose", () => waiting.then(() => HttpResponse.json({ data: { id: deal.id, version: 9, stage_id: "x" } }))));
    renderSignedIn(
      <ErasureWatch>
        <EndingSheet
          ending="lose"
          deal={{ ...card, id, held_until: hold.until }}
          stage={stages.find(({ kind }) => kind === "lost")!}
          onClose={onClose}
        />
      </ErasureWatch>,
      everything,
    );
    await screen.findByRole("note");
    await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
    await lose();
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    release();
    await waitFor(() => expect(heard).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(replaceDocument).toHaveBeenLastCalledWith(goes, expect.stringContaining("Negócio marcado como perdido.")));
  });

  it.each([
    ["lose", "answers"],
    ["close", "answers"],
    ["lose", "loses the answer"],
    ["close", "loses the answer"],
  ] as const)("takes a deal that is gone as done, when it said that a customer leaves (%s, the API %s)", async (ending, how) => {
    window.history.replaceState(null, "", `/negocios/${card.id}`);
    onTestFinished(() => window.history.replaceState(null, "", "/"));
    deal = { ...ready, fee: { typed: "amount_cents", amount_cents: 910_000 }, missing: { deal: [], contacts: [] }, hold };
    server.use(
      http.post(`*/api/deals/:id/${ending}`, () => {
        answers.read = () => refuse(404, "not_found");
        return how === "answers" ? refuse(404, "not_found") : HttpResponse.error();
      }),
    );
    openHeld(ending);
    await screen.findByRole("note");
    if (ending === "lose") {
      await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
      await lose();
    } else await press("Fechar negócio");
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/negocios", {
        warning: "Não encontramos este negócio. Ele pode já ter saído da imobiliária.",
      }),
    );
    expect(screen.queryByText("Não encontramos este negócio. Ele pode já ter sido removido ou ter saído da sua lista.")).not.toBeInTheDocument();
  });

  it("keeps the way to the commissions in the notice of the new page", async () => {
    deal = { ...ready, hold };
    open("close", "fechado", [...everything, "finance:manage"], { shown: { ...card, held_until: hold.until } });
    await screen.findByRole("note");
    await fill("Honorários em %", "2,6");
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", {
        text: expect.stringContaining("A comissão vai para o Financeiro"),
        link: { label: "Ver comissões", href: "/financeiro/comissoes" },
      }),
    );
  });

  it.each([
    ["the commissions, when they can be read", ["finance:manage"], "2,6", { label: "Ver comissões", href: "/financeiro/comissoes" }],
    ["the property, without commissions to read", [], "2,6", { label: "Ver imóvel", href: "/imoveis/imovel" }],
    ["the property, with a fee of zero", ["finance:manage"], "0", { label: "Ver imóvel", href: "/imoveis/imovel" }],
  ])("has one link in the notice of the new page of a deal with a property: %s", async (_, more, fee, link) => {
    const property = { id: "imovel", code: "IM-0042", is_removed: false, lacks_owner_in_deal: false };
    deal = { ...ready, hold, linked_property: property };
    server.use(
      http.get("*/api/properties/imovel/owners", () => HttpResponse.json({ data: { property_version: 1, owners: [] } })),
    );
    open("close", "fechado", [...everything, ...more, "property:read"], { properties: true });
    expect(await screen.findByText("O imóvel não tem proprietário informado.")).toBeInTheDocument();
    expect(screen.getByRole("note")).toHaveTextContent("Bia Inventada sai e é entregue a Davi Teste.");
    await fill("Honorários em %", fee);
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", { text: expect.stringContaining("Negócio fechado"), link }),
    );
  });

  it("has no link to a property that may leave with the closing", async () => {
    const property = { id: "imovel", code: "IM-0042", is_removed: false, lacks_owner_in_deal: false };
    deal = { ...ready, hold: { ...hold, property_leaves: true }, linked_property: property };
    server.use(
      http.get("*/api/properties/imovel/owners", () => HttpResponse.json({ data: { property_version: 1, owners: [] } })),
    );
    open("close", "fechado", [...everything, "property:read"], { properties: true });
    expect(await screen.findByText("O imóvel não tem proprietário informado.")).toBeInTheDocument();
    await fill("Honorários em %", "2,6");
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", expect.stringContaining("Negócio fechado")),
    );
  });

  it("says who leaves when it closes, and never confirms the deal, which stays", async () => {
    deal = { ...ready, hold };
    openHeld("close");
    expect(await screen.findByRole("note")).toHaveTextContent(
      "O negócio fechado fica na imobiliária. Bia Inventada sai e é entregue a Davi Teste. Os dados que o fechamento exige continuam no negócio.",
    );
    expect(screen.getByText(/O cliente não volta\.$/)).toBeInTheDocument();
    await fill("Honorários em %", "2,6");
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", "Negócio fechado. O cliente foi entregue ao corretor."),
    );
    expect(sent[0]!.body).toMatchObject({ confirms_customer_leaves: true });
    expect(sent[0]!.body).not.toHaveProperty("confirms_deal_leaves");
  });

  it("says that a property leaves when it closes, also when nobody does", async () => {
    deal = { ...ready, hold: { ...hold, customer_leaves: false, leaving_contact_ids: [], property_leaves: true } };
    openHeld("close");
    expect(await screen.findByRole("note")).toHaveTextContent(
      /^O negócio fechado fica na imobiliária\. Um imóvel do corretor também sai da imobiliária\.$/,
    );
    expect(screen.getByRole("button", { name: "Fechar negócio" })).toHaveAccessibleDescription(/Um imóvel do corretor/);
    expect(screen.getByText(/informando o motivo\. O imóvel não volta\.$/)).toBeInTheDocument();
    await fill("Honorários em %", "2,6");
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(
        "/",
        "Negócio fechado. Um imóvel do corretor também saiu da imobiliária.",
      ),
    );
    expect(sent[0]!.body).toMatchObject({ confirms_property_leaves: true });
    expect(sent[0]!.body).not.toHaveProperty("confirms_customer_leaves");
    expect(sent[0]!.body).not.toHaveProperty("confirms_deal_leaves");
  });

  it("asks again when a property starts to leave while it closes, and keeps what was typed", async () => {
    deal = { ...ready, hold };
    openHeld("close");
    await screen.findByRole("note");
    await fill("Honorários em %", "2,6");
    answers.end = () => {
      deal = { ...ready, hold: { ...hold, property_leaves: true } };
      answers = {};
      return refuse(422, "validation", "confirms_property_leaves", "Um imóvel do corretor também sai da imobiliária. Confirme para continuar.");
    };
    await confirm();
    await waitFor(() => expect(screen.getByText(changed).closest("[tabindex='-1']")).toHaveFocus());
    expect(screen.getByRole("note")).toHaveTextContent(/Um imóvel do corretor também sai da imobiliária\./);
    expect(screen.getByLabelText("Honorários em %")).toHaveValue("2,6");
    expect(sent).toHaveLength(1);
    expect(sent[0]!.body).not.toHaveProperty("confirms_property_leaves");
    await confirm();
    await waitFor(() => expect(sent[1]?.body).toMatchObject({ confirms_property_leaves: true }));
  });

  it("asks again when a customer starts to leave while it closes, and keeps what was typed", async () => {
    deal = { ...ready, hold: { ...hold, customer_leaves: false, leaving_contact_ids: [] } };
    openHeld("close");
    await screen.findByRole("button", { name: "Fechar negócio" });
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
    await fill("Honorários em %", "2,6");
    answers.end = () => {
      deal = { ...ready, hold };
      answers = {};
      return refuse(422, "validation", "confirms_customer_leaves", "O cliente sai da imobiliária.");
    };
    await confirm();
    await waitFor(() => expect(screen.getByText(changed).closest("[tabindex='-1']")).toHaveFocus());
    expect(screen.getByLabelText("Honorários em %")).toHaveValue("2,6");
    expect(sent[0]!.body).not.toHaveProperty("confirms_customer_leaves");
    await confirm();
    await waitFor(() => expect(sent[1]?.body).toMatchObject({ confirms_customer_leaves: true }));
  });
});

// The page of a deal goes on reading it behind the sheet, and after it closes.
const useReadingOfPage = () =>
  useQuery({
    queryKey: ["customers", "deal", card.id],
    queryFn: async () => {
      const response = await fetch(new URL(`/api/deals/${card.id}`, window.location.origin));
      if (!response.ok) throw new Error("read");
      return (await response.json()).data as Schemas["DealDto"];
    },
  });

describe("losing a deal without a hold, with its page reading behind", () => {
  function Page() {
    const { data } = useReadingOfPage();
    return <p>Versão {data?.version}</p>;
  }
  async function openOverPage() {
    const { client } = renderSignedIn(
      <>
        <Page />
        <EndingSheet ending="lose" deal={ready} stage={stages[3]!} onClose={onClose} />
      </>,
      everything,
    );
    await screen.findByText("Versão 4");
    await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
    return () => client.refetchQueries({ queryKey: ["customers", "deal"] });
  }
  const sentOld = [{ path: "lose", body: { version: 4, reason: "price" } }];

  it("sends the version it opened with, so that the change of someone else is not hidden", async () => {
    const readAgain = await openOverPage();
    deal = { ...ready, version: 5 };
    await act(readAgain);
    expect(await screen.findByText("Versão 5")).toBeInTheDocument();
    await press("Marcar como perdido");
    await waitFor(() => expect(sent).toEqual(sentOld));
  });

  it("shows the conflict in the open sheet, and loses it only after reloading", async () => {
    const readAgain = await openOverPage();
    server.use(
      http.post("*/api/deals/:id/lose", async ({ request }) => {
        const { version } = (await request.json()) as Schemas["LoseDealBody"];
        if (version !== deal.version) return refuse(409, "conflict");
        return HttpResponse.json({ data: { id: deal.id, version: 6, stage_id: "perdido" } });
      }),
    );
    deal = { ...ready, version: 5 };
    await act(readAgain);
    expect(await screen.findByText("Versão 5")).toBeInTheDocument();
    await press("Marcar como perdido");
    const conflict = await screen.findByText("Este negócio mudou em outro lugar.");
    expect(onClose).not.toHaveBeenCalled();
    await press("Recarregar");
    await waitFor(() => expect(conflict).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
    await press("Marcar como perdido");
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });

  it("sends also when that read failed", async () => {
    const readAgain = await openOverPage();
    answers.read = () => refuse(500);
    await act(readAgain);
    expect(screen.queryByText("Não foi possível ver o que sai da imobiliária.")).not.toBeInTheDocument();
    await press("Marcar como perdido");
    await waitFor(() => expect(sent).toEqual(sentOld));
  });

  it("does not wait for that read", async () => {
    const readAgain = await openOverPage();
    server.use(http.get("*/api/deals/:id", () => new Promise<never>(() => {})));
    act(() => void readAgain());
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.queryByText("Verificando…")).not.toBeInTheDocument();
    await press("Marcar como perdido");
    await waitFor(() => expect(sent).toEqual(sentOld));
  });
});

describe("an ending whose answer was lost", () => {
  const closed = { ...ready, version: 5, stage_id: "fechado", closed_on: "2026-12-22", fee: { typed: "amount_cents" as const, amount_cents: 0 }, missing: null };
  const lost = { ...ready, version: 5, stage_id: "perdido", loss_reason: "price" as const, missing: null };
  const reopened = { ...ready, version: 6, stage_id: "visita" };
  const cases = [
    ["close", closed, "Negócio fechado.", "o negócio foi fechado"],
    ["lose", lost, "Negócio marcado como perdido.", "o negócio foi marcado como perdido"],
    ["reopen", reopened, "Negócio reaberto.", "o negócio foi reaberto"],
  ] as const;

  async function send(ending: Ending) {
    if (ending === "reopen") deal = closed;
    open(ending, "visita");
    if (ending === "lose") {
      await userEvent.click(await screen.findByRole("radio", { name: "Preço" }));
      return press("Marcar como perdido");
    }
    if (ending === "reopen") {
      await userEvent.type(await screen.findByLabelText("Motivo"), "Voltou");
      return press("Reabrir negócio");
    }
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "0");
    await confirm();
  }

  it.each(cases)("shows the usual result when the deal is as asked (%s)", async (ending, after, said) => {
    answers.end = () => {
      deal = after;
      return HttpResponse.error();
    };
    await send(ending);
    expect(await screen.findByText(said)).toBeInTheDocument();
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(sent).toHaveLength(1);
  });

  it.each(cases)("says that it cannot tell when the deal is as before, and keeps the sheet (%s)", async (ending, after, said, what) => {
    answers.end = () => HttpResponse.error();
    await send(ending);
    const unsure = `Não deu para confirmar se ${what}. Verifique sua conexão e confira o negócio antes de repetir.`;
    expect(await screen.findByText(unsure)).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
    // The first request got there only after the reading: the second one finds another version.
    answers.end = () => {
      deal = after;
      return refuse(409, "conflict");
    };
    await press({ close: "Fechar negócio", lose: "Marcar como perdido", reopen: "Reabrir negócio" }[ending]);
    expect(await screen.findByText(said)).toBeInTheDocument();
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });

  it.each([
    ["close", { ...closed, value_cents: 34_000_000 }],
    ["close", { ...closed, fee: { typed: "amount_cents", amount_cents: 100 } }],
    ["close", { ...closed, closed_on: "2026-12-21" }],
    ["close", { ...closed, property_title: "Outro título" }],
    ["lose", { ...lost, loss_reason: "gave_up" }],
    ["reopen", { ...reopened, stage_id: "novo" }],
  ] as const)("does not take what is not as asked for its own (%s)", async (ending, after) => {
    answers.end = () => {
      deal = after;
      return HttpResponse.error();
    };
    await send(ending);
    expect(await screen.findByText(/^Não deu para confirmar se o negócio/)).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("does not read the deal after a conflict alone: somebody else changed it", async () => {
    answers.end = () => {
      deal = lost;
      return refuse(409, "conflict");
    };
    await send("lose");
    expect(await screen.findByText("Este negócio mudou em outro lugar.")).toBeInTheDocument();
  });

  it("cannot tell when the reading is lost too, and takes the second try as the first one", async () => {
    answers.end = () => {
      deal = lost;
      answers.read = () => HttpResponse.error();
      return HttpResponse.error();
    };
    await send("lose");
    expect(await screen.findByText(/^Não deu para confirmar se o negócio foi marcado como perdido/)).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
    delete answers.read;
    answers.end = () => refuse(409, "conflict");
    await press("Marcar como perdido");
    expect(await screen.findByText("Negócio marcado como perdido.")).toBeInTheDocument();
  });

  it("cannot tell when the reading has no answer in ten seconds, and keeps what was typed", async () => {
    const start = AbortSignal.timeout.bind(AbortSignal);
    const limits: number[] = [];
    const timeout = vi.spyOn(AbortSignal, "timeout").mockImplementation((limit) => {
      limits.push(limit);
      return start(50);
    });
    onTestFinished(() => timeout.mockRestore());
    answers.end = () => {
      server.use(http.get("*/api/deals/:id", () => delay("infinite")));
      return HttpResponse.error();
    };
    await send("lose");
    expect(await screen.findByText(/^Não deu para confirmar se o negócio foi marcado como perdido/)).toBeInTheDocument();
    expect(limits).toEqual([10_000]);
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: "Preço" })).toBeChecked();
  });

  it("does not say that it was not done when the second try meets a conflict after the sheet closed", async () => {
    answers.end = () => HttpResponse.error();
    await send("lose");
    await screen.findByText(/^Não deu para confirmar/);
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(http.post("*/api/deals/:id/lose", () => held.then(() => refuse(409, "conflict"))));
    answers.read = () => HttpResponse.error();
    await press("Marcar como perdido");
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    release();
    expect(await screen.findByText("Não deu para confirmar se o negócio foi marcado como perdido. Confira o negócio antes de repetir.")).toBeInTheDocument();
    expect(screen.queryByText(/não foi marcado como perdido/)).not.toBeInTheDocument();
  });

  it("cannot tell when the deal is not given any more", async () => {
    answers.end = () => {
      answers.read = () => refuse(404, "not_found");
      return HttpResponse.error();
    };
    await send("lose");
    expect(await screen.findByText(/^Não deu para confirmar se o negócio foi marcado como perdido/)).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });
});

describe("losing and reopening", () => {
  it("requires the reason, and the text only of another one", async () => {
    open("lose", "perdido");
    const dialog = within(await screen.findByRole("dialog", { name: `Marcar negócio de ${bia.name} como perdido` }));
    const send = () => userEvent.click(dialog.getByRole("button", { name: "Marcar como perdido" }));
    await send();
    expect(await dialog.findByText("Escolha um motivo.")).toBeInTheDocument();
    await userEvent.click(dialog.getByRole("radio", { name: "Outro" }));
    await send();
    expect(await dialog.findByText("Conte o que aconteceu.")).toBeInTheDocument();
    await userEvent.type(dialog.getByLabelText("Conte o que aconteceu"), "Mudou de cidade");
    await send();
    expect(await screen.findByText("Negócio marcado como perdido.")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "lose", body: { version: 3, reason: "other", text: "Mudou de cidade" } }]);
  });

  it("does not send a text that was typed for another reason", async () => {
    open("lose", "perdido");
    await userEvent.click(await screen.findByRole("radio", { name: "Outro" }));
    await userEvent.type(screen.getByLabelText("Conte o que aconteceu"), "x");
    await userEvent.click(screen.getByRole("radio", { name: "Preço" }));
    await press("Marcar como perdido");
    await waitFor(() => expect(sent).toEqual([{ path: "lose", body: { version: 3, reason: "price" } }]));
  });

  it.each([
    ["lose", "perdido", "Marcar como perdido", "O negócio não foi marcado como perdido: ele mudou em outro lugar antes."],
    ["reopen", "visita", "Reabrir negócio", "O negócio não foi reaberto: ele mudou em outro lugar antes."],
  ] as const)("says what was not done when someone changed the deal first (%s)", async (ending, stage, send, text) => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(http.post(`*/api/deals/:id/${ending}`, () => held.then(() => refuse(409, "conflict"))));
    open(ending, stage);
    if (ending === "lose") await userEvent.click(await screen.findByRole("radio", { name: "Preço" }));
    else await userEvent.type(await screen.findByLabelText("Motivo"), "Voltou");
    await press(send);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    release();
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it.each([
    ["warns", bia],
    ["does not warn", caio],
  ])("%s before reopening what may not close again, only for the main customer", async (what, who) => {
    const parties = ready.parties.map((party) => (party.contact_id === who.contact_id ? { ...party, left_on: "2026-12-21" } : party));
    renderSignedIn(
      <EndingSheet ending="reopen" deal={{ ...ready, closed_on: "2026-12-20", missing: null, parties }} stage={stages[1]!} onClose={onClose} />,
      everything,
    );
    const button = await screen.findByRole("button", { name: "Reabrir negócio" });
    if (what === "warns") {
      expect(button).toHaveAccessibleDescription(
        "O cliente principal saiu da imobiliária. Depois de reabrir, pode não ser possível fechar este negócio de novo.",
      );
    } else expect(screen.queryByText(/saiu da imobiliária/)).not.toBeInTheDocument();
  });

  const inTheBook = "Se a comissão já entrou, ela continua no livro. Confira em Comissões antes de confirmar a nova.";

  it("tells of the commission that may be in the book only who opens Financeiro", async () => {
    const { unmount } = open("reopen", "visita", [...everything, "finance:access"]);
    expect(await screen.findByText(inTheBook)).toBeInTheDocument();
    unmount();
    open("reopen", "visita");
    await screen.findByRole("button", { name: "Reabrir negócio" });
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(2));
    expect(screen.queryByText(/comissão/)).not.toBeInTheDocument();
  });

  it("closes again with the date of the closing that was undone, and forgets it then", async () => {
    const help = "Esta data veio do fechamento anterior. Troque se mudou.";
    const sheet = (ending: Ending, closed_on?: string) => (
      <EndingSheet key={`${ending}${sent.length}`} ending={ending} deal={{ ...card, closed_on }} stage={stages[1]!} onClose={onClose} />
    );
    const { rerender } = renderSignedIn(sheet("reopen", "2026-11-28"), everything);
    await userEvent.type(await screen.findByLabelText("Motivo"), "Valor errado");
    await press("Reabrir negócio");
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    rerender(sheet("close"));
    await screen.findByRole("button", { name: "Fechar negócio" });
    expect(screen.getByLabelText("Data de fechamento")).toHaveValue("2026-11-28");
    expect(screen.getByLabelText("Data de fechamento")).toHaveAccessibleDescription(help);
    await fill("Honorários em reais", "0");
    await confirm();
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(2));
    expect(sent.at(-1)).toMatchObject({ path: "close", body: { closed_on: "2026-11-28" } });
    rerender(sheet("close"));
    await screen.findByRole("button", { name: "Fechar negócio" });
    expect(screen.getByLabelText("Data de fechamento")).toHaveValue(businessDate());
    expect(screen.queryByText(help)).not.toBeInTheDocument();
  });

  it("reopens with a reason, to the stage where the card was dropped", async () => {
    open("reopen", "visita");
    await waitFor(() => expect(screen.getAllByRole("option").map(({ textContent }) => textContent)).toEqual(["Novo", "Visita"]));
    expect(screen.getByLabelText("Voltar para a etapa")).toHaveValue("visita");
    await press("Reabrir negócio");
    expect(await screen.findByText("Conte por que está reabrindo.")).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText("Motivo"), "Banco pediu outro contrato");
    await press("Reabrir negócio");
    expect(await screen.findByText("Negócio reaberto.")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "reopen", body: { version: 3, reason: "Banco pediu outro contrato", stage_id: "visita" } }]);
  });
});

it("leads from the closing to the development, and asks nothing about an owner", async () => {
  deal = {
    ...ready,
    fee: { typed: "amount_cents", amount_cents: 910_000, percentage: "2.6000" },
    missing: { deal: [], contacts: [] },
    linked_development: { id: "empreendimento", name: "Residencial Inventado", developer_name: "Construtora Exemplo", is_removed: false },
  };
  open("close", "fechado", [...everything, "property:read"], { properties: true });
  // The field is there before the deal, which says what is linked.
  await waitFor(() =>
    expect(screen.getByLabelText("Título do imóvel")).toHaveAccessibleDescription(
      "Escreva o número da unidade na descrição, não no título. Não escreva nome de pessoa: este texto também aparece no Financeiro.",
    ),
  );
  expect(screen.queryByText(/proprietário/)).not.toBeInTheDocument();
  await confirm();
  expect(await screen.findByText("Negócio fechado.")).toBeInTheDocument();
  await press("Ver empreendimento");
  expect(push).toHaveBeenLastCalledWith("/imoveis/empreendimentos/empreendimento");
});

describe("the price of the floor plan, beside the value", () => {
  const show = (current_price: object, developments = true) => {
    deal = {
      ...ready,
      fee: { typed: "amount_cents", amount_cents: 910_000, percentage: "2.6000" },
      missing: { deal: [], contacts: [] },
      linked_development: {
        id: "empreendimento",
        name: "Residencial Inventado",
        developer_name: "Construtora Exemplo",
        is_removed: false,
        floor_plan: { id: "planta", name: "2 quartos", is_removed: false },
        current_price: { price_cents: 35_000_000, state: "in_force", ...current_price },
      },
    };
    open("close", "fechado", [...everything, "property:read"], { properties: true, developments });
  };
  const value = () => screen.getByLabelText("Valor de venda em reais");
  const expired = { state: "expired", ends_on: "2026-11-30" };

  it("says that the list expired, and closes all the same", async () => {
    show(expired);
    await waitFor(() => expect(value()).toHaveAccessibleDescription("Na última tabela: R$ 350.000,00, vencida em 30/11/2026."));
    await confirm();
    expect(await screen.findByText("Negócio fechado.")).toBeInTheDocument();
    expect(sent.at(-1)).toMatchObject({ path: "close", body: { sale_value_cents: 35_000_000 } });
  });

  it("says another price in force", async () => {
    show({ price_cents: 36_000_000 });
    await waitFor(() => expect(value()).toHaveAccessibleDescription("Na tabela atual: R$ 360.000,00."));
  });

  it.each([
    ["the price of the deal", {}, true],
    ["developments turned off", expired, false],
  ])("says nothing with %s", async (_, price, developments) => {
    show(price, developments);
    await waitFor(() => expect(screen.getByLabelText("Honorários em reais")).toHaveValue("9.100,00"));
    expect(value()).not.toHaveAccessibleDescription();
  });
});

describe("the unit of the deal", () => {
  const warning = "Esta unidade está reservada para outro negócio.";
  it.each([
    ["another deal", null, true, true],
    ["this deal", "own", true, false],
    ["another deal, with the units turned off", null, false, false],
  ])("reserved for %s: warns or not, and closes all the same", async (_, reservedFor, units, isTold) => {
    const asked: string[] = [];
    deal = {
      ...ready,
      fee: { typed: "amount_cents", amount_cents: 910_000, percentage: "2.6000" },
      missing: { deal: [], contacts: [] },
      linked_development: {
        id: "empreendimento",
        name: "Residencial Inventado",
        developer_name: "Construtora Exemplo",
        is_removed: false,
        floor_plan: { id: "planta", name: "2 quartos", is_removed: false },
        unit_id: "unidade",
      },
    };
    server.use(
      http.get("*/api/developments/:id/units/:unit", ({ request }) => {
        asked.push(request.url);
        return HttpResponse.json({
          data: {
            id: "unidade",
            development_id: "empreendimento",
            floor_plan_id: "planta",
            version: 2,
            number: "101",
            situation: "reserved",
            checked_on: "2026-12-20",
            is_removed: false,
            reservation: { ends_at: "2027-01-05T17:00:00Z", is_deal_open: true, deal_id: reservedFor && deal.id },
          },
        });
      }),
    );
    open("close", "fechado", [...everything, "property:read"], { properties: true, developments: true, units });
    if (isTold) expect(await screen.findByText(warning)).toBeInTheDocument();
    await confirm();
    expect(await screen.findByText("Negócio fechado.")).toBeInTheDocument();
    if (!isTold) expect(screen.queryByText(warning)).not.toBeInTheDocument();
    expect(asked.length > 0).toBe(units);
  });
});

describe("the fee agreed in the authorization", () => {
  const linked = { id: "imovel", code: "IM-0042", is_removed: false, lacks_owner_in_deal: false };
  const authorization = (more: Partial<Schemas["PropertyAuthorizationDto"]> = {}): Schemas["PropertyAuthorizationDto"] => ({
    id: "autorizacao",
    version: 1,
    created_at: "2026-12-01T15:00:00Z",
    given_to: "Ana Exemplo",
    is_changeable: true,
    is_exclusive: false,
    purpose: "sale",
    removed_signers: 0,
    signers: [],
    standing: "in_force",
    starts_on: "2026-12-01",
    fee_percentage: "5.0000",
    ...more,
  });
  const show = async (
    all: Schemas["PropertyAuthorizationDto"][] | (() => Response),
    { isOn = true, permissions = [...everything, "property:read"] } = {},
  ) => {
    const asked = vi.fn();
    if (deal === ready) deal = { ...ready, linked_property: linked };
    server.use(
      http.get("*/api/properties/imovel/owners", () => HttpResponse.json({ data: { property_version: 1, owners: [] } })),
      http.get("*/api/properties/imovel/authorizations", () => {
        asked();
        return typeof all === "function" ? all() : HttpResponse.json({ data: all });
      }),
    );
    const { client } = open("close", "fechado", permissions, { properties: true });
    act(
      () =>
        void client.setQueryData<object>(
          currentUserKey,
          (user) => user && { ...user, authorization_fee_hint_enabled: isOn || undefined },
        ),
    );
    await screen.findByLabelText("Honorários em %");
    return asked;
  };
  const settled = () => act(() => new Promise((resolve) => setTimeout(resolve, 50)));

  it.each([
    ["percentage", {}, "Honorários na autorização: 5%", "Usar 5%", { percentage: "5" }],
    ["amount", { fee_percentage: null, fee_cents: 910_000 }, "Honorários na autorização: R$ 9.100,00", "Usar R$ 9.100,00", { amount_cents: 910_000 }],
  ])("fills the %s only when asked, and closes with it", async (_, agreed, line, button, fee) => {
    await show([authorization(agreed)]);
    expect(await screen.findByText(line)).toBeInTheDocument();
    expect(screen.getByLabelText("Honorários em %")).toHaveValue("");
    expect(screen.getByLabelText("Honorários em reais")).toHaveValue("");
    await fill("Honorários em reais", "1.000,00");
    await press(button);
    const [percentage, amount] = "percentage" in fee ? ["5", "17.500,00"] : ["2,6", "9.100,00"];
    expect(screen.getByLabelText("Honorários em %")).toHaveValue(percentage);
    expect(screen.getByLabelText("Honorários em reais")).toHaveValue(amount);
    expect(screen.getByText("Honorários da autorização preenchidos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: button })).toHaveFocus();
    expect(sent).toEqual([]);
    await confirm();
    await waitFor(() => expect(sent).toEqual([{ path: "close", body: expect.objectContaining({ fee }) }]));
  });

  it("says when it is for sale and rent", async () => {
    await show([authorization({ purpose: "sale_and_rent", standing: "expiring" })]);
    expect(await screen.findByText("Honorários na autorização, para venda e locação: 5%")).toBeInTheDocument();
  });

  it("uses the one in force, not the next one", async () => {
    const next = authorization({ id: "proxima", standing: "scheduled", starts_on: "2027-01-10", fee_percentage: "4.0000" });
    const before = authorization({ id: "anterior", standing: "replaced", starts_on: "2026-01-10", fee_percentage: "6.0000" });
    await show([next, before, authorization()]);
    expect(await screen.findByText("Honorários na autorização: 5%")).toBeInTheDocument();
  });

  it.each<[string, Schemas["PropertyAuthorizationDto"][] | (() => Response)]>([
    ["expired", [authorization({ standing: "expired" })]],
    ["ended", [authorization({ standing: "ended" })]],
    ["replaced", [authorization({ standing: "replaced" })]],
    ["not started", [authorization({ standing: "scheduled", starts_on: "2027-01-10" })]],
    ["only for rent", [authorization({ purpose: "rent" })]],
    ["without a fee", [authorization({ fee_percentage: null })]],
    ["of before an expired one", [authorization({ purpose: "sale_and_rent", starts_on: "2026-01-10" }), authorization({ id: "vencida", standing: "expired" })]],
    ["not read", () => refuse(403)],
  ])("says nothing of an authorization %s", async (_, all) => {
    const asked = await show(all);
    await waitFor(() => expect(asked).toHaveBeenCalled());
    await settled();
    expect(screen.queryByText(/Honorários na autorização/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Fechar negócio" })).toBeEnabled();
  });

  it.each<[string, Partial<Schemas["DealDto"]>, Parameters<typeof show>[1]]>([
    ["it is off", {}, { isOn: false }],
    ["the person cannot read documents", {}, { permissions: ["customer:read", "customer:write", "deal:close", "property:read"] }],
    ["the person cannot read properties", {}, { permissions: everything }],
    ["the deal has a fee of zero", { fee: { typed: "amount_cents", amount_cents: 0, percentage: "0.0000" } }, {}],
    ["the property was removed", { linked_property: { ...linked, is_removed: true } }, {}],
    ["there is no property", { linked_property: null }, {}],
  ])("asks for nothing when %s", async (_, more, access) => {
    deal = { ...ready, linked_property: linked, ...more };
    const asked = await show([authorization()], access);
    await settled();
    expect(asked).not.toHaveBeenCalled();
    expect(screen.queryByText(/Honorários na autorização/)).not.toBeInTheDocument();
  });
});

describe("the owner of the linked property", () => {
  const rui = { contact_id: "rui", name: "Rui Inventado", whatsapp, is_removed: false };
  const rita = { ...rui, contact_id: "rita", name: "Rita Inventada" };
  const linked = { id: "imovel", code: "IM-0042", is_removed: false, lacks_owner_in_deal: true };
  const warning = "O proprietário do imóvel não está neste negócio.";
  const buyerOnly = [{ contact_id: "bia", role: "buyer" }];
  const named = "Rui Inventado, proprietário do imóvel, não está neste negócio.";
  const show = (owners: (Omit<typeof rui, "contact_id"> & { contact_id: string | null })[], lacks: boolean | null = true, permissions = everything) => {
    deal = {
      ...ready,
      fee: { typed: "amount_cents", amount_cents: 910_000, percentage: "2.6000" },
      missing: { deal: [], contacts: [] },
      parties: ready.parties.slice(0, 1),
      linked_property: { ...linked, lacks_owner_in_deal: lacks },
    };
    server.use(
      http.get("*/api/properties/imovel/owners", () => HttpResponse.json({ data: { property_version: 1, owners } })),
      http.patch("*/api/deals/:id", async ({ request }) => {
        const body = (await request.json()) as { parties: { contact_id: string; role: "buyer" | "seller" }[] };
        sent.push({ path: "deal", body });
        deal = {
          ...deal,
          version: deal.version + 1,
          linked_property: { ...linked, lacks_owner_in_deal: false },
          parties: body.parties.map((party) => ({ ...rui, ...party, is_main: party.role === "buyer" })),
        };
        return HttpResponse.json({ data: { id: deal.id, version: deal.version, stage_id: deal.stage_id } });
      }),
    );
    return open("close", "fechado", [...permissions, "property:read"], { properties: true });
  };

  it("is included before closing", async () => {
    show([rui]);
    expect(await screen.findByText(named)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Incluir proprietário" }));
    await waitFor(() => expect(screen.queryByText(named)).not.toBeInTheDocument());
    expect(sent.filter(({ path }) => path === "deal")).toEqual([
      { path: "deal", body: { version: 4, parties: [...buyerOnly, { contact_id: "rui", role: "seller" }] } },
    ]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Fechar negócio" })).toHaveFocus());
  });

  it("is chosen when there are several", async () => {
    show([rui, rita]);
    expect(await screen.findByText(warning)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Incluir proprietário" }));
    await userEvent.click(screen.getByRole("button", { name: "Incluir proprietário" }));
    expect(await screen.findByText("Escolha quem incluir.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: rita.name }));
    await userEvent.click(screen.getByRole("button", { name: "Incluir proprietário" }));
    await waitFor(() =>
      expect(sent.filter(({ path }) => path === "deal")).toEqual([
        { path: "deal", body: { version: 4, parties: [...buyerOnly, { contact_id: "rita", role: "seller" }] } },
      ]),
    );
  });

  it("is asked to who manages the account when every owner is a customer of somebody else", async () => {
    show([{ ...rui, contact_id: null }]);
    expect(await screen.findByText(/Peça ao titular ou a um administrador para incluir\./)).toBeInTheDocument();
    expect(screen.getByText(warning)).toBeInTheDocument();
    expect(screen.queryByText(/inclua antes de fechar/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Incluir proprietário" })).not.toBeInTheDocument();
  });

  it("is said to be removed from the customers when no other is left", async () => {
    show([{ ...rui, is_removed: true }]);
    expect(await screen.findByText(/O cadastro do proprietário foi removido de Clientes\./)).toBeInTheDocument();
    expect(screen.queryByText(/Peça ao titular|inclua antes de fechar/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Incluir proprietário" })).not.toBeInTheDocument();
  });

  it("is asked to who manages the account when one is a customer of somebody else and the other was removed", async () => {
    show([{ ...rui, is_removed: true }, { ...rita, contact_id: null }]);
    expect(await screen.findByText(/Peça ao titular ou a um administrador para incluir\./)).toBeInTheDocument();
    expect(screen.queryByText(/foi removido de Clientes/)).not.toBeInTheDocument();
  });

  it("does not stop the closing, which leads to the property", async () => {
    show([rui]);
    await screen.findByText(named);
    await confirm();
    expect(await screen.findByText("Negócio fechado.")).toBeInTheDocument();
    await press("Ver imóvel");
    expect(push).toHaveBeenLastCalledWith("/imoveis/imovel");
  });

  it("leads to the commission and to the property", async () => {
    show([rui], true, [...everything, "finance:manage"]);
    await screen.findByText(named);
    await confirm();
    expect(await screen.findByRole("button", { name: "Ver comissões" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ver imóvel" })).toBeInTheDocument();
  });

  it("is asked to the captor by who does not see the owners, which are not read", async () => {
    const read = vi.fn();
    show([rui], null);
    server.use(http.get("*/api/properties/imovel/owners", () => void read()));
    const text = "Confira com quem capta o imóvel se o proprietário precisa entrar neste negócio.";
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByText(warning)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Incluir proprietário" })).not.toBeInTheDocument();
    expect(read).not.toHaveBeenCalled();
  });

  it("is missing in the property", async () => {
    show([], false);
    expect(await screen.findByText("O imóvel não tem proprietário informado.")).toBeInTheDocument();
    expect(screen.queryByText(warning)).not.toBeInTheDocument();
  });

  it("is not said to be missing when the only one was removed from the customers", async () => {
    const read = vi.fn<() => void>();
    show([{ ...rui, is_removed: true }], false);
    server.events.on("response:mocked", ({ request }) => {
      if (request.url.endsWith("/api/properties/imovel/owners")) read();
    });
    await waitFor(() => expect(read).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 50));
    server.events.removeAllListeners();
    expect(screen.queryByText("O imóvel não tem proprietário informado.")).not.toBeInTheDocument();
  });

  it("can be read again after a failure, and the focus goes to the button that includes", async () => {
    show([rui]);
    server.use(http.get("*/api/properties/imovel/owners", () => refuse(500), { once: true }));
    expect(await screen.findByText("Não foi possível carregar os proprietários.")).toBeInTheDocument();
    expect(screen.getByText(warning)).toBeInTheDocument();
    await press("Tentar novamente");
    expect(await screen.findByText(named)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Incluir proprietário" })).toHaveFocus());
  });
});

// Next hides the page left behind in an Activity, and shows the same one on the way back.
describe("on a page left behind", () => {
  function openPage(ending: Ending, stage: string) {
    function Page() {
      const asked = useRequestedSheet<{ ending: Ending }>();
      useReadingOfPage();
      return (
        <>
          <button onClick={() => asked.show({ ending })}>Abrir</button>
          {asked.request && (
            <ControlledSheet
              key={asked.turn}
              ending={asked.request.ending}
              deal={card}
              stage={stages.find(({ id }) => id === stage)!}
              open={asked.open}
              onOpenChange={asked.onOpenChange}
              onClose={() => {
                asked.clear();
                onClose();
              }}
            />
          )}
        </>
      );
    }
    renderSignedIn(
      <>
        <PageLeftBehind>
          <Page />
        </PageLeftBehind>
        <Toaster />
      </>,
      everything,
    );
  }
  function held(path: "close" | "lose" | "reopen", answer: () => Response) {
    let release = () => {};
    const waiting = new Promise<void>((resolve) => (release = resolve));
    server.use(http.post(`*/api/deals/:id/${path}`, () => waiting.then(answer)));
    return () => act(async () => release());
  }
  async function openLose() {
    openPage("lose", "perdido");
    await press("Abrir");
    await userEvent.click(await screen.findByRole("radio", { name: "Outro" }));
    await fill("Conte o que aconteceu", "Desistiu da mudança");
    // jsdom blurs a field after hiding it, which no browser does.
    await userEvent.tab();
  }
  const confirmLoss = () => press("Marcar como perdido");

  it("keeps what was typed, and closes as usual afterwards", async () => {
    await openLose();
    for (let visit = 0; visit < 2; visit++) {
      await hidePage(true);
      expect(onClose).not.toHaveBeenCalled();
      await hidePage(false);
      expect(screen.getByLabelText("Conte o que aconteceu")).toHaveValue("Desistiu da mudança");
    }
    await confirmLoss();
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });

  it("is closed on the way back when the deal was ended meanwhile, and opens again", async () => {
    await openLose();
    const release = held("lose", () => HttpResponse.json({ data: { id: deal.id, version: 9, stage_id: "x" } }));
    await confirmLoss();
    await hidePage(true);
    await release();
    expect(await screen.findByText("Negócio marcado como perdido.")).toBeInTheDocument();
    await hidePage(false);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Abrir");
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(screen.queryByLabelText("Conte o que aconteceu")).not.toBeInTheDocument();
  });

  it.each([
    [500, "internal", /^Não deu para confirmar se o negócio foi marcado como perdido/, /^Não deu para confirmar/],
    [409, "conflict", "O negócio não foi marcado como perdido: ele mudou em outro lugar antes.", "Este negócio mudou em outro lugar."],
  ])("shows a failure (%s) that arrived meanwhile in a notice and in the sheet, which can send again", async (status, code, notice, inSheet) => {
    await openLose();
    const release = held("lose", () => refuse(status, code));
    await confirmLoss();
    await hidePage(true);
    await release();
    expect(await screen.findByText(notice)).toBeInTheDocument();
    await hidePage(false);
    const sheet = within(screen.getByRole("dialog"));
    expect(sheet.getByText(inSheet)).toBeInTheDocument();
    expect(sheet.getByLabelText("Conte o que aconteceu")).toHaveValue("Desistiu da mudança");
    server.use(http.post("*/api/deals/:id/lose", () => HttpResponse.json({ data: { id: deal.id, version: 9, stage_id: "x" } })));
    await confirmLoss();
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });

  it("marks what is missing to close when the answer arrived meanwhile", async () => {
    openPage("close", "fechado");
    await press("Abrir");
    await screen.findByRole("button", { name: "Fechar negócio" });
    await fill("Honorários em reais", "0");
    const release = held("close", () =>
      HttpResponse.json({ error: { code: "missing", field: null, message: "x", missing: { deal: ["property_title"], contacts: [] } } }, { status: 422 }),
    );
    await confirm();
    await hidePage(true);
    await release();
    expect(await screen.findByText("O negócio não foi fechado: faltam dados.")).toBeInTheDocument();
    await hidePage(false);
    expect(await screen.findByText("Falta 1 item para fechar.")).toBeInTheDocument();
    expect(screen.getByLabelText("Título do imóvel")).toBeInvalid();
    expect(screen.getByLabelText("Honorários em reais")).toHaveValue("0,00");
  });

  it("sends once when the button is pressed again before the answer", async () => {
    await openLose();
    const ended = vi.fn(() => HttpResponse.json({ data: { id: deal.id, version: 9, stage_id: "x" } }));
    const release = held("lose", ended);
    const requests = vi.fn();
    server.events.on("request:start", ({ request }) => {
      if (request.url.endsWith("/lose")) requests();
    });
    onTestFinished(() => server.events.removeAllListeners());
    await confirmLoss();
    await hidePage(true);
    await hidePage(false);
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Salvando…" }));
    await release();
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(requests).toHaveBeenCalledOnce();
  });

  it("keeps the reason to reopen, and a failure that arrived meanwhile", async () => {
    deal = { ...ready, stage_id: "fechado", closed_on: "2026-12-20", missing: null };
    openPage("reopen", "visita");
    await press("Abrir");
    await fill("Motivo", "Banco pediu outro contrato");
    await userEvent.tab();
    const release = held("reopen", () => refuse(500));
    await press("Reabrir negócio");
    await hidePage(true);
    await release();
    expect(await screen.findByText(/^Não deu para confirmar se o negócio foi reaberto/)).toBeInTheDocument();
    await hidePage(false);
    const sheet = within(screen.getByRole("dialog"));
    expect(sheet.getByText(/^Não deu para confirmar se o negócio foi reaberto/)).toBeInTheDocument();
    expect(sheet.getByLabelText("Motivo")).toHaveValue("Banco pediu outro contrato");
  });

  it("shows on the form of the buyer a failure that arrived meanwhile", async () => {
    deal = { ...ready, missing: { deal: [], contacts: [lacks("rg")] } };
    openPage("close", "fechado");
    await press("Abrir");
    await userEvent.type(await screen.findByLabelText("RG"), "1234567");
    await userEvent.tab();
    const { held: waiting, release } = heldRequest();
    server.use(http.patch("*/api/contacts/:id", () => waiting.then(() => refuse(500))));
    await press(`Salvar dados de ${bia.name}`);
    await hidePage(true);
    release();
    const notice = await screen.findByText(/^Não deu para confirmar se os dados foram salvos/);
    expect(within(notice.closest("li")!).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    await hidePage(false);
    const form = within(screen.getByRole("form", { name: `Dados de ${bia.name}` }));
    expect(form.getByText(/^Não deu para confirmar se foi salvo/)).toBeInTheDocument();
    expect(form.getByLabelText("RG")).toHaveValue("1234567");
  });

  it("stays open when the reload of an earlier sheet shows that the deal is already closed", async () => {
    answers.end = () => refuse(409, "conflict");
    await openLose();
    await confirmLoss();
    const { held: waiting, release } = heldRequest();
    const ended = { ...ready, stage_id: "fechado", closed_on: "2026-12-22", missing: null };
    await screen.findByRole("button", { name: "Recarregar" });
    server.use(http.get("*/api/deals/:id", () => waiting.then(() => HttpResponse.json({ data: ended }))));
    await press("Recarregar");
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Abrir");
    await userEvent.click(await screen.findByRole("radio", { name: "Outro" }));
    await fill("Conte o que aconteceu", "Outro motivo");
    release();
    expect(await screen.findByText(/A página já mostra a versão atual\.$/)).toBeInTheDocument();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getByLabelText("Conte o que aconteceu")).toHaveValue("Outro motivo");
  });
});

describe("a rental", () => {
  const rented = { ...card, funnel: "rent" as const };
  beforeEach(() => {
    deal = { ...ready, funnel: "rent", missing: { deal: [], contacts: [] } };
  });

  it("is marked as rented with only the day, and says what it does not register", async () => {
    open("close", "fechado", [...everything, "finance:manage"], { shown: rented });
    expect(await screen.findByRole("heading", { name: "Marcar negócio de Bia Inventada como alugado" })).toBeInTheDocument();
    expect(screen.queryByLabelText("Título do imóvel")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Valor de venda em reais")).not.toBeInTheDocument();
    expect(screen.getByText(/nenhuma comissão vai para o Financeiro/)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Marcar como alugado" }));
    expect(screen.queryByText("Falta para fechar")).not.toBeInTheDocument();
    expect(await screen.findByText("Negócio marcado como alugado.")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "close", body: { version: 4, closed_on: "2026-12-22", erasure_request_ids: [] } }]);
    expect(screen.queryByText(/A comissão vai para o Financeiro/)).not.toBeInTheDocument();
  });

  it("is lost for having rented elsewhere", async () => {
    open("lose", "perdido", everything, { shown: rented });
    expect(await screen.findByRole("radio", { name: "Alugou com outra pessoa" })).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Comprou com outra pessoa" })).not.toBeInTheDocument();
  });
});
