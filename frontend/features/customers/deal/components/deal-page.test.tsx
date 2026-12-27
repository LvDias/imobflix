import { act, screen, waitFor, within, fireEvent } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { focusManager, onlineManager, type QueryClient } from "@tanstack/react-query";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { businessDate } from "@/components/shared/business-date";
import { pageHasToGo } from "@/components/shared/hold-browser";
import { changeNotSaved } from "@/components/shared/messages";
import { Toaster } from "@/components/ui/sonner";
import type { MergeSheetType } from "@/features/customers/shared/components/privacy-slots";
import { drawFramesEarly, member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { EndingSheet as RealEndingSheet } from "@/features/customers/closing/components/ending-sheet";
import type { components } from "@/lib/api/schema";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { server } from "@/test/server";
import "@/test/nothing-seen";
import type { EndingRequest } from "./deal-actions";
import { useReadingOnReturn } from "@/components/shared/use-reading-on-return";
import { DealPage } from "./deal-page";
import { askBefore } from "./missing";
import { bia, caio, lead, list, openDeal, refuse, serveDeal, stages } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

type Schemas = components["schemas"];
type Contacts = Schemas["MissingToCloseDto"]["contacts"];

const { replace, push } = vi.hoisted(() => ({ replace: vi.fn(), push: vi.fn() }));
const replaceDocument = vi.hoisted(() => vi.fn());
vi.mock("@/lib/session", async (original) => ({ ...(await original<object>()), replaceDocument }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ replace, push, back: vi.fn() }) }));

const assistant = ["customer:read", "customer:write"];
const owner = [...assistant, "customer:document", "customer:manage", "deal:close"];
let deal: Schemas["DealDto"];
let changes: unknown[];

const open = (
  permissions = owner,
  EndingSheet?: React.ComponentType<EndingRequest>,
  search = "",
  kind?: "individual" | "agency",
) =>
  (openRowsWhenShown("Ver tudo"), renderSignedIn(
    <NuqsTestingAdapter hasMemory searchParams={search}>
      <PageLeftBehind>
        <main>
          <DealPage id={openDeal.id} EndingSheet={EndingSheet} />
        </main>
      </PageLeftBehind>
      <Toaster />
    </NuqsTestingAdapter>,
    permissions,
    kind,
  ));
const section = (name: string) => screen.findByRole("region", { name });
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
// The closed row has the same name as the button inside it, which is the one that asks.
const removeButtons = () => screen.queryAllByRole("button", { name: "Remover negócio" });
const askRemoval = () => press("Remover negócio");
const save = async (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
const answerDeal = () =>
  HttpResponse.json({ data: { id: deal.id, version: deal.version, stage_id: deal.stage_id } });

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  replace.mockReset();
  serveMembers([member("membro-ana", "Ana Exemplo", true), member("membro-caio", "Caio Membro")]);
  deal = openDeal;
  changes = [];
  serveDeal(() => deal);
  server.use(
    http.patch("*/api/deals/:id", async ({ request }) => {
      changes.push(await request.json());
      deal = { ...deal, version: deal.version + 1 };
      return answerDeal();
    }),
  );
  return () => vi.useRealTimers();
});

describe("labels", () => {
  const vip = { id: "vip", name: "VIP", color: "blue" as const, version: 1 };
  const launch = { id: "lancamento", name: "Lançamento", color: "green" as const, version: 1 };

  it("saves a chosen label when the list of labels is gone and did not come back", async () => {
    const sent: unknown[] = [];
    server.use(
      http.get("*/api/labels", () => HttpResponse.json({ data: [launch, vip] })),
      http.patch("*/api/deals/:id/labels", async ({ request }) => {
        sent.push(await request.json());
        return HttpResponse.json({ data: [launch, vip] });
      }),
    );
    const { client } = open();
    await press(/^Editar etiquetas/);
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(await within(dialog).findByRole("checkbox", { name: "VIP" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Lançamento" }));
    const list = client.getQueryCache().find({ queryKey: ["customers", "labels"] });
    act(() => list?.setState({ data: undefined, dataUpdatedAt: 0, error: new Error("lost"), status: "error" }));
    expect(await within(dialog).findByText("Não foi possível carregar.")).toBeInTheDocument();
    await save(dialog);
    await waitFor(() => expect(sent).toEqual([{ add: [vip.id, launch.id], remove: [] }]));
  });
});

describe("a possible duplicate", () => {
  const MergeSheet: MergeSheetType = ({ contact, other, sheet }) =>
    sheet.open && (
      <p>
        Unir {contact.name} com {other?.name}
      </p>
    );
  const show = (permissions = owner, kind?: "individual" | "agency") =>
    (openRowsWhenShown("Ver tudo"), renderSignedIn(
      <NuqsTestingAdapter>
        <DealPage id={openDeal.id} MergeSheet={MergeSheet} />
        <Toaster />
      </NuqsTestingAdapter>,
      permissions,
      kind,
    ));
  const match = (id: string, name: string, reasons: string[]) => ({ id, name, whatsapp: "+5562999990000", reasons });

  beforeEach(() => {
    deal = { ...openDeal, possible_duplicate: true };
    server.use(
      http.post("*/api/contacts/matches", () =>
        HttpResponse.json({
          data: [
            match(bia.contact_id, bia.name, ["whatsapp", "name"]),
            match("beatriz", "Beatriz Inventada", ["whatsapp"]),
            match("outra", "Bia Invente", ["name"]),
          ],
        }),
      ),
    );
  });

  it("lists who has the same WhatsApp and opens the merge with that person", async () => {
    show();
    const found = await screen.findByRole("list", { name: "Clientes com este WhatsApp" });
    expect(within(found).getAllByRole("link").map(({ textContent }) => textContent)).toEqual(["Beatriz Inventada"]);
    await press("Unir cadastros com Beatriz Inventada");
    expect(screen.getByText("Unir Bia Inventada com Beatriz Inventada")).toBeInTheDocument();
  });

  it("shows neither phone, link nor duplicate for a customer who left the agency", async () => {
    const matches = vi.fn();
    server.use(http.post("*/api/contacts/matches", () => void matches()));
    const left = "Cliente que saiu da imobiliária";
    deal = {
      ...deal,
      parties: deal.parties.map((party) => (party.is_main ? { ...party, name: left, access: "deal", whatsapp: null } : party)),
    };
    show(owner, "agency");
    const parties = await section("Participantes");
    const row = within(parties).getByText(left).closest("li");
    expect(row).toHaveTextContent(/Comprador/);
    expect(row).not.toHaveTextContent(/\+|\d{4}/);
    expect(within(parties).queryByRole("link", { name: left })).not.toBeInTheDocument();
    expect(screen.queryByText(/Clientes com este WhatsApp/)).not.toBeInTheDocument();
    expect(matches).not.toHaveBeenCalled();
  });

  it("names who left with the broker in a closed deal, with the day and without a link", async () => {
    deal = {
      ...deal,
      closed_on: "2026-12-20",
      missing: null,
      parties: deal.parties.map((party) => (party.is_main ? { ...party, whatsapp: null, left_on: "2026-12-21" } : party)),
    };
    show(owner, "agency");
    const parties = await section("Participantes");
    const row = within(parties).getByText(bia.name).closest("li")!;
    expect(row).toHaveTextContent("O cadastro foi entregue ao corretor em 21/12/2026.");
    expect(within(row).queryByRole("link")).not.toBeInTheDocument();
    expect(within(parties).getByRole("link", { name: caio.name })).toBeInTheDocument();
    expect(within(parties).getAllByText(/foi entregue/)).toHaveLength(1);
  });

  it.each([
    ["left with the broker", { name: "Cliente que saiu da imobiliária", whatsapp: null, left_on: "2026-12-21" }, "Só este negócio muda."],
    ["was erased", { name: "Pessoa removida" }, "Só este negócio muda."],
    ["is still there", {}, "O cadastro do cliente continua."],
  ])("does not promise a record that is not there: %s", async (_, change, text) => {
    deal = { ...deal, parties: deal.parties.map((party) => (party.is_main ? party : { ...party, ...change })) };
    show(owner, "agency");
    const parties = await section("Participantes");
    const { name } = deal.parties.find(({ is_main }) => !is_main)!;
    await userEvent.click(within(parties).getByRole("button", { name: `Mais ações de ${name}` }));
    await userEvent.click(within(parties).getByRole("button", { name: `Remover do negócio : ${name}` }));
    expect(await screen.findByRole("alertdialog")).toHaveAccessibleDescription(text);
  });

  it.each([
    ["is open", null, {}, 2],
    ["is closed", "2026-12-20", {}, 2],
    ["has somebody who left", "2026-12-20", { left_on: "2026-12-21" }, 0],
    ["has somebody whose data was erased", null, { name: "Pessoa removida" }, 0],
    ["has somebody without a number to read", null, { whatsapp: null }, 0],
  ])("offers to write and to call only who can be reached, when the deal %s", async (_, closed_on, change, links) => {
    const reached: { whatsapp: string | null; name?: string } = { whatsapp: "+5562999990000", ...change };
    deal = { ...deal, closed_on, parties: deal.parties.map((party) => ({ ...party, ...reached })) };
    show(owner);
    const [main, other] = within(await section("Participantes")).getAllByRole("listitem");
    const top = screen.getByRole("heading", { level: 1 }).closest("header")!;
    // The number of the main customer is at the top of the page, and only there.
    for (const [place, name] of [[top, reached.name ?? bia.name], [other, reached.name ?? caio.name]] as const) {
      const reach = within(place).queryAllByRole("link", { name: /^(Escrever no WhatsApp|Ligar): / });
      expect(reach).toHaveLength(links);
      for (const link of reach) expect(link).toHaveAccessibleName(expect.stringContaining(name));
    }
    expect(within(main).queryByRole("link", { name: /^(Escrever no WhatsApp|Ligar): / })).not.toBeInTheDocument();
    expect(within(top).queryAllByText(/^\(\d\d\) /)).toHaveLength(links / 2);
    if (links > 0) expect(within(main).queryByText(/^\(\d\d\) /)).not.toBeInTheDocument();
  });

  it("tells the others whom to ask, and takes the mark away", async () => {
    server.use(
      http.delete("*/api/deals/:id/possible-duplicate", () => {
        deal = { ...deal, possible_duplicate: false };
        return new HttpResponse(null, { status: 204 });
      }),
    );
    show(assistant);
    expect(await screen.findByText(/peça ao titular da conta/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Unir cadastros/ })).not.toBeInTheDocument();
    await press("Não é repetido");
    await waitFor(() => expect(screen.queryByText(/Há outros clientes/)).not.toBeInTheDocument());
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
  });
});

it("in an agency, tells a broker that they merge only what they brought", async () => {
  deal = { ...openDeal, possible_duplicate: true };
  server.use(http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })));
  open(assistant, undefined, "", "agency");
  expect(await screen.findByText(/você trouxe os dois/)).toBeInTheDocument();
});

describe("the people of a deal", () => {
  const editPeople = async (kind: "individual" | "agency") => {
    serveMembers([
      ...openDeal.assignees.map(({ id, name }) => member(id, name)),
      member("davi", "Davi Teste"),
      member("eva", "Eva Teste"),
      { ...member("gil", "Gil Teste"), role: "admin" },
    ]);
    open(owner, undefined, "", kind);
    await press("Editar Responsáveis e data");
    const sheet = within(await screen.findByRole("dialog"));
    await userEvent.click(await sheet.findByRole("checkbox", { name: "Davi Teste" }));
    return sheet;
  };

  it("in an agency, says that a broker added does not get the record", async () => {
    const sheet = await editPeople("agency");
    expect(sheet.getByText(/^Davi Teste vai ver este negócio.* a menos que Davi Teste já tenha acesso/)).toBeInTheDocument();
    expect(sheet.getByText("Para dar acesso, troque o responsável na ficha do cliente.")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("checkbox", { name: "Eva Teste" }));
    await userEvent.click(sheet.getByRole("checkbox", { name: "Gil Teste" }));
    expect(sheet.getByText(/^Davi Teste e Eva Teste vão ver este negócio.* a menos que já tenham acesso/)).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("checkbox", { name: "Davi Teste" }));
    await userEvent.click(sheet.getByRole("checkbox", { name: "Eva Teste" }));
    expect(sheet.queryByText(/ver este negócio/)).not.toBeInTheDocument();
  });

  it("says nothing in an individual account", async () => {
    const sheet = await editPeople("individual");
    expect(sheet.queryByText(/ver este negócio/)).not.toBeInTheDocument();
  });
});

describe("the open card", () => {
  it("shows its people, property, fee and the data of its leads", async () => {
    open();
    expect(await screen.findByRole("heading", { level: 1, name: bia.name })).toBeInTheDocument();
    expect(within(await section("Imóvel e valores")).getByText(/R\$ 9\.100,00/).closest("dd")).toHaveTextContent(
      "R$ 9.100,00 (2,6%)",
    );
    const interest = within(await section("Dados do interesse"));
    expect(interest.getByText("Quero visitar no sábado.")).toBeInTheDocument();
    expect(interest.getByText("Anúncio")).toBeInTheDocument();
    expect(interest.getByText("rede-social")).not.toBeVisible();
    await userEvent.click(interest.getByRole("button", { name: "Dados da campanha" }));
    expect(interest.getByText("rede-social")).toBeVisible();
    expect(interest.queryByText("Parcela desejada")).not.toBeInTheDocument();
    const [main, seller] = within(await section("Participantes")).getAllByRole("listitem");
    expect(main).toHaveTextContent("Principal");
    expect(main).toHaveTextContent("Falta: CPF, RG, endereço");
    expect(seller).toHaveTextContent("Vendedor");
  });

  it("names in one line what the property of the deal does not have yet", async () => {
    deal = { ...deal, development: null, floor_plan: null, property_use: null, property_type: null, fee: null };
    open();
    const area = await section("Imóvel e valores");
    expect(within(area).getAllByRole("term").map(({ textContent }) => textContent)).toEqual(["Título do imóvel", "Valor"]);
    expect(area).toHaveTextContent("Não informado: empreendimento, planta, uso, tipo, honorários.");
  });

  it("does not name the fee to who cannot see it", async () => {
    deal = { ...deal, property_title: null, development: null, floor_plan: null, property_use: null, property_type: null, value_cents: null, fee: null };
    open(assistant);
    const area = await section("Imóvel e valores");
    expect(area).toHaveTextContent("Nada informado.");
    expect(area).not.toHaveTextContent(/honorários/i);
  });

  it("opens the sending of a file only when asked, when there is one already, and then it stays", async () => {
    const file = { kind: "contract", content_type: "application/pdf", size_bytes: 1000, created_at: "2026-12-01T15:00:00Z" };
    server.use(
      http.get("*/api/contact-documents", () =>
        HttpResponse.json({ data: [{ ...file, id: "arquivo", file_name: "contrato.pdf", contact_id: null }] }),
      ),
    );
    open();
    const files = within(await section("Arquivos"));
    const send = await files.findByRole("button", { name: "Enviar arquivo" });
    expect(files.queryByLabelText("Tipo do documento")).not.toBeInTheDocument();
    await userEvent.click(send);
    expect(files.getByLabelText("De quem é?")).toHaveFocus();
    expect(files.getByRole("button", { name: "Escolher arquivo" })).toBeInTheDocument();
    expect(send).not.toBeInTheDocument();
  });

  it("asks for the first file with nothing to open", async () => {
    open();
    expect(await within(await section("Arquivos")).findByLabelText("Tipo do documento")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Enviar arquivo" })).not.toBeInTheDocument();
  });

  it("in an agency, asks to erase a file that only the sender may remove", async () => {
    const file = { kind: "contract", content_type: "application/pdf", size_bytes: 1000, created_at: "2026-12-01T15:00:00Z" };
    server.use(
      http.get("*/api/erasure-requests", () => list([])),
      http.get("*/api/contacts/:id/anonymize", () =>
        HttpResponse.json({ data: { contest_until: "2027-01-03", rentals: [], erased_rental_files: [], leaving_units: [], deals_with_other_people: [], properties: [], kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [], arrived_from: [] } }),
      ),
      http.get("*/api/contact-documents", () =>
        HttpResponse.json({ data: [{ ...file, id: "arquivo", file_name: "contrato.pdf", contact_id: bia.contact_id }] }),
      ),
      http.delete("*/api/contact-documents/:id", () =>
        HttpResponse.json(
          { error: { code: "refused", field: null, message: "Só essa pessoa pode remover." } },
          { status: 409 },
        ),
      ),
    );
    open(owner, undefined, "", "agency");
    await press("Remover contrato.pdf");
    await press("Remover");
    expect(await screen.findByText("Só essa pessoa pode remover.")).toBeInTheDocument();
    await press("Pedir para apagar um arquivo (Contrato)");
    const sheet = await screen.findByRole("dialog", { name: "Pedir para apagar dados" });
    expect(await within(sheet).findByText(/um arquivo \(Contrato\) de Bia Inventada/)).toBeInTheDocument();
  });

  it("says nothing about the fee or files without the permissions", async () => {
    const files = vi.fn();
    server.use(http.get("*/api/contact-documents", () => files()));
    deal = { ...openDeal, fee: undefined, missing: { ...openDeal.missing!, deal: [] } };
    open(assistant);
    await section("Imóvel e valores");
    await press("Editar Imóvel e valores");
    expect(await screen.findByLabelText("Valor em reais (opcional)")).toBeInTheDocument();
    expect(screen.queryByText(/honorários/i)).not.toBeInTheDocument();
    expect(document.getElementById("arquivos")).toBeNull();
    expect(files).not.toHaveBeenCalled();
    await save(screen.getByRole("dialog"));
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(changes[0]).not.toHaveProperty("fee");
  });

  it("says when it is gone or could not be loaded", async () => {
    server.use(http.get("*/api/deals/:id", () => refuse(422), { once: true }));
    open();
    expect(await screen.findByText("Não foi possível carregar este negócio.")).toBeInTheDocument();
    server.use(http.get("*/api/deals/:id", () => refuse(404, "not_found")));
    await press("Tentar novamente");
    expect(await screen.findByRole("heading", { level: 1, name: "Não encontramos este negócio" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver negócios" })).toHaveAttribute("href", "/negocios");
  });

  it("keeps the other blocks when one fails", async () => {
    server.use(http.get("*/api/deals/:id/checklist", () => refuse(422)));
    open();
    expect(await within(await section("Checklist")).findByText("Não foi possível carregar.")).toBeInTheDocument();
    expect(await screen.findByText("Nenhuma próxima ação.")).toBeInTheDocument();
  });
});

describe("a deal held because its broker left", () => {
  const hold = { until: "2027-01-10", broker_name: "Davi Teste", customer_leaves: true, deal_leaves: true, leaves_outside_deal: false, property_leaves: false, leaving_contact_ids: [bia.contact_id] };

  it.each([
    ["the customer and the deal leave", {}, "Davi Teste, que trouxe este cliente, saiu da imobiliária. Se o negócio não fechar até lá, o cliente e o negócio são entregues ao corretor. Use os dados do cliente só para este negócio."],
    ["the broker has no name", { broker_name: null }, "O corretor que trouxe este cliente saiu da imobiliária. Se o negócio não fechar até lá, o cliente e o negócio são entregues ao corretor. Use os dados do cliente só para este negócio."],
    ["only the deal leaves", { customer_leaves: false, leaving_contact_ids: [] }, "Davi Teste, que trouxe este cliente, saiu da imobiliária. Se o negócio não fechar até lá, ele é entregue ao corretor. O cliente continua, por causa de outro negócio retido."],
    ["only another person of the deal leaves", { deal_leaves: false, leaving_contact_ids: [caio.contact_id] }, `Davi Teste saiu da imobiliária. Quando o negócio terminar, ou no fim do prazo, ${caio.name} é entregue ao corretor. O negócio continua na imobiliária.`],
    ["two people leave", { deal_leaves: false, leaving_contact_ids: [bia.contact_id, caio.contact_id] }, `Davi Teste saiu da imobiliária. Quando o negócio terminar, ou no fim do prazo, ${bia.name} e ${caio.name} são entregues ao corretor. O negócio continua na imobiliária.`],
    ["who leaves is not in the deal any more", { deal_leaves: false, leaving_contact_ids: [] }, "Davi Teste saiu da imobiliária. Quando o negócio terminar, ou no fim do prazo, um cliente do corretor que não está neste negócio é entregue ao corretor. O negócio continua na imobiliária."],
    ["the deal leaves with somebody else, and the main customer stays", { leaving_contact_ids: [caio.contact_id] }, `Davi Teste, que trouxe este cliente, saiu da imobiliária. Se o negócio não fechar até lá, o negócio e também ${caio.name} são entregues ao corretor. ${bia.name} continua na imobiliária. Use os dados do cliente só para este negócio.`],
    ["the deal leaves with who is not in it any more", { leaving_contact_ids: [] }, `Davi Teste, que trouxe este cliente, saiu da imobiliária. Se o negócio não fechar até lá, o negócio e também um cliente do corretor que não está neste negócio são entregues ao corretor. ${bia.name} continua na imobiliária. Use os dados do cliente só para este negócio.`],
    ["the deal leaves with everybody", { leaving_contact_ids: [bia.contact_id, caio.contact_id] }, `Davi Teste, que trouxe este cliente, saiu da imobiliária. Se o negócio não fechar até lá, o negócio e também ${bia.name} e ${caio.name} são entregues ao corretor. Use os dados do cliente só para este negócio.`],
    ["nothing leaves", { customer_leaves: false, deal_leaves: false, leaving_contact_ids: [] }, "Davi Teste saiu da imobiliária e pode ter comissão neste negócio. O negócio continua na imobiliária depois do prazo."],
    ["only a property leaves", { customer_leaves: false, deal_leaves: false, leaving_contact_ids: [], property_leaves: true }, "Davi Teste saiu da imobiliária e pode ter comissão neste negócio. O negócio continua na imobiliária depois do prazo. Quando o negócio terminar, ou no fim do prazo, um imóvel do corretor também sai da imobiliária."],
  ])("says until when, and what happens when %s", async (_, change, text) => {
    deal = { ...openDeal, hold: { ...hold, ...change } };
    open();
    expect((await screen.findByText(/^Retido até o fim do dia/)).parentElement).toHaveTextContent(
      `Retido até o fim do dia 10/01/2027. ${text}`,
    );
    expect(screen.getByText("10/01/2027", { selector: "[data-slot=badge] time" })).toBeInTheDocument();
  });

  it("says nothing without a hold", async () => {
    open();
    await section("Participantes");
    expect(screen.queryByText(/Retido|saiu da imobiliária/)).not.toBeInTheDocument();
  });

  it("shows why the API refuses to remove it, and stays", async () => {
    const why = "Este negócio está retido e não pode ser removido.";
    deal = { ...openDeal, hold };
    server.use(http.delete("*/api/deals/:id", () => refuse(409, "refused", null, why)));
    open();
    await askRemoval();
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover negócio" }));
    expect(await screen.findByText(why)).toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
  });
});

describe("releasing a held deal", () => {
  const hold = { until: "2027-01-10", broker_name: "Davi Teste", customer_leaves: true, deal_leaves: true, leaves_outside_deal: false, property_leaves: false, leaving_contact_ids: [bia.contact_id] };
  let bodies: unknown[];
  let answers: (() => Response)[];
  const button = () => screen.findByRole("button", { name: `Liberar negócio de ${bia.name}` });
  const confirm = async () =>
    userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Liberar" }));

  beforeEach(() => {
    bodies = [];
    answers = [];
    deal = { ...openDeal, hold };
    replaceDocument.mockClear();
    onTestFinished(() => document.documentElement.removeAttribute(pageHasToGo));
    window.history.replaceState(null, "", `/negocios/${openDeal.id}`);
    onTestFinished(() => window.history.replaceState(null, "", "/"));
    server.use(
      http.post("*/api/deals/:id/release", async ({ request }) => {
        bodies.push(await request.json());
        return answers.shift()?.() ?? new HttpResponse(null, { status: 204 });
      }),
    );
  });

  it("asks first, confirms what it showed and goes back to the list", async () => {
    open();
    await userEvent.click(await button());
    expect(await screen.findByRole("alertdialog", { name: `Liberar o negócio de ${bia.name}?` })).toHaveAccessibleDescription(
      "O cliente e o negócio saem da imobiliária agora e são entregues a Davi Teste. Não dá para desfazer.",
    );
    expect(bodies).toEqual([]);
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/negocios", "Negócio liberado. O cliente foi entregue ao corretor."),
    );
    expect(bodies).toEqual([{ version: 4, confirms_customer_leaves: true, confirms_deal_leaves: true }]);
  });

  it("asks first when only a property leaves, and opens the page of the deal again", async () => {
    deal = { ...openDeal, hold: { ...hold, customer_leaves: false, deal_leaves: false, leaving_contact_ids: [], property_leaves: true } };
    open();
    await userEvent.click(await button());
    expect(await screen.findByRole("alertdialog")).toHaveAccessibleDescription(
      "Um imóvel do corretor também sai da imobiliária agora. O negócio e o cliente continuam. Não dá para desfazer.",
    );
    expect(bodies).toEqual([]);
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(
        `/negocios/${openDeal.id}`,
        "Negócio liberado. Um imóvel do corretor também saiu da imobiliária.",
      ),
    );
    expect(bodies).toEqual([{ version: 4, confirms_property_leaves: true }]);
  });

  it("acts at once when nothing leaves, and stays on the page", async () => {
    deal = { ...openDeal, hold: { ...hold, customer_leaves: false, deal_leaves: false, leaving_contact_ids: [] } };
    answers.push(() => {
      deal = { ...openDeal, version: 5 };
      return new HttpResponse(null, { status: 204 });
    });
    open();
    await userEvent.click(await button());
    expect(await screen.findByText("Negócio liberado. O cliente continua na imobiliária.")).toBeInTheDocument();
    expect(bodies).toEqual([{ version: 4 }]);
    await waitFor(() => expect(screen.queryByText(/^Retido até o fim/)).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
    expect(replace).not.toHaveBeenCalled();
  });

  it("shows what changed when something else leaves, and asks again", async () => {
    deal = { ...openDeal, hold: { ...hold, customer_leaves: false, leaving_contact_ids: [] } };
    answers.push(() => {
      deal = { ...openDeal, hold };
      return refuse(422, "validation", "confirms_customer_leaves", "O cliente sai da imobiliária.");
    });
    open();
    await userEvent.click(await button());
    await confirm();
    const alert = await screen.findByText("O que sai da imobiliária mudou. Confira e confirme de novo.");
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(bodies).toEqual([{ version: 4, confirms_deal_leaves: true }]);
    await userEvent.click(await button());
    await confirm();
    await waitFor(() => expect(bodies[1]).toEqual({ version: 4, confirms_customer_leaves: true, confirms_deal_leaves: true }));
  });

  it("closes the question and warns when a read changes what leaves", async () => {
    const { client } = open();
    await userEvent.click(await button());
    await screen.findByRole("alertdialog");
    deal = { ...openDeal, hold: { ...hold, leaves_outside_deal: true } };
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal"] }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    const alert = screen.getByText("O que sai da imobiliária mudou. Confira e confirme de novo.");
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(alert.closest("[tabindex='-1']")).toHaveFocus();
    expect(bodies).toEqual([]);
  });

  it("warns once, and leaves the focus where the person types when the page is read again", async () => {
    const { client } = open();
    await userEvent.click(await button());
    await screen.findByRole("alertdialog");
    const changed = { ...hold, leaves_outside_deal: true };
    deal = { ...openDeal, hold: changed };
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal"] }));
    const alert = await screen.findByText("O que sai da imobiliária mudou. Confira e confirme de novo.");
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    const section = await screen.findByRole("region", { name: "Descrição" });
    await userEvent.click(within(section).getByRole("button", { name: /Adicionar|Editar/ }));
    const text = within(section).getByRole("textbox");
    await userEvent.type(text, "Prefere ");
    deal = { ...openDeal, property_title: "Outro título", hold: changed };
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal"] }));
    expect(await screen.findAllByText("Outro título")).not.toHaveLength(0);
    expect(alert).toBeInTheDocument();
    expect(text).toHaveFocus();
    await userEvent.keyboard("andar alto");
    expect(text).toHaveValue("Prefere andar alto");
  });

  it("takes the focus again when what leaves changes a second time with the question open", async () => {
    const { client } = open();
    const text = "O que sai da imobiliária mudou. Confira e confirme de novo.";
    const change = async (changed: Partial<typeof hold>) => {
      await userEvent.click(await button());
      const question = await screen.findByRole("alertdialog");
      await waitFor(() => expect(question).toContainElement(document.activeElement as HTMLElement));
      deal = { ...openDeal, hold: { ...hold, ...changed } };
      await act(() => client.refetchQueries({ queryKey: ["customers", "deal"] }));
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
      return screen.getByText(text);
    };
    const first = await change({ leaves_outside_deal: true });
    expect(first.closest("[tabindex='-1']")).toHaveFocus();
    const second = await change({ leaves_outside_deal: false });
    expect(second).not.toBe(first);
    expect(second.closest("[tabindex='-1']")).toHaveFocus();
    expect(bodies).toEqual([]);
  });

  it("asks about the description that was typed before it sends anything", async () => {
    open();
    const section = await screen.findByRole("region", { name: "Descrição" });
    await userEvent.click(within(section).getByRole("button", { name: /Adicionar|Editar/ }));
    const text = within(section).getByRole("textbox");
    await userEvent.type(text, "Prefere andar alto");
    await userEvent.click(await button());
    expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toHaveAccessibleDescription(/volte e salve antes/);
    await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
    await waitFor(() => expect(text).toHaveFocus());
    expect(text).toHaveValue("Prefere andar alto");
    await userEvent.click(await button());
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    expect(bodies).toEqual([]);
    expect(await screen.findByRole("alertdialog", { name: `Liberar o negócio de ${bia.name}?` })).toBeInTheDocument();
    await confirm();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledOnce());
    expect(bodies).toHaveLength(1);
  });

  it("goes back to the text also when the move sheet was the way to lose the deal", async () => {
    open([...owner, "deal:close"], () => <p>Folha aberta</p>);
    const section = await screen.findByRole("region", { name: "Descrição" });
    await userEvent.click(within(section).getByRole("button", { name: /Adicionar|Editar/ }));
    const text = within(section).getByRole("textbox");
    await userEvent.type(text, "x");
    await userEvent.click(await screen.findByRole("button", { name: "Mover para" }));
    const sheet = within(await screen.findByRole("dialog"));
    await userEvent.click(sheet.getByRole("radio", { name: "Perdido" }));
    await userEvent.click(sheet.getByRole("button", { name: "Mover" }));
    await userEvent.click(await screen.findByRole("button", { name: "Continuar editando" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(text).toHaveFocus());
    expect(screen.queryByText("Folha aberta")).not.toBeInTheDocument();
  });

  it("asks about the description before the sheet that closes the deal opens", async () => {
    open([...owner, "deal:close"], () => <p>Folha aberta</p>);
    const section = await screen.findByRole("region", { name: "Descrição" });
    await userEvent.click(within(section).getByRole("button", { name: /Adicionar|Editar/ }));
    await userEvent.type(within(section).getByRole("textbox"), "x");
    await userEvent.click(await screen.findByRole("button", { name: "Fechar negócio" }));
    const discard = await screen.findByRole("button", { name: "Descartar" });
    expect(screen.queryByText("Folha aberta")).not.toBeInTheDocument();
    await userEvent.click(discard);
    expect(await screen.findByText("Folha aberta")).toBeInTheDocument();
  });

  it("is not held by a description typed while it was sent", async () => {
    let release = () => {};
    const waiting = new Promise<void>((resolve) => (release = resolve));
    server.use(http.post("*/api/deals/:id/release", () => waiting.then(() => new HttpResponse(null, { status: 204 }))));
    open();
    await userEvent.click(await button());
    await confirm();
    const section = await screen.findByRole("region", { name: "Descrição" });
    await userEvent.click(within(section).getByRole("button", { name: /Adicionar|Editar/ }));
    await userEvent.type(within(section).getByRole("textbox"), "x");
    expect(window.dispatchEvent(new Event("beforeunload", { cancelable: true }))).toBe(false);
    release();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(
        "/negocios",
        {
          warning:
            "Negócio liberado. O cliente foi entregue ao corretor. O que você estava digitando ou enviando pode não ter sido salvo. Confira antes de repetir.",
        },
      ),
    );
    expect(window.dispatchEvent(new Event("beforeunload", { cancelable: true }))).toBe(true);
  });

  it("takes a deal that is gone as released, without saying that it was removed", async () => {
    answers.push(() => refuse(404, "not_found", null, "x"));
    open();
    await userEvent.click(await button());
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/negocios", {
        warning: "Não encontramos este negócio. Ele pode já ter saído da imobiliária.",
      }),
    );
  });

  const unsure = "Não deu para confirmar se o negócio foi liberado. Verifique sua conexão e confira em Negócios antes de repetir.";
  const released = "Este negócio não está mais retido. Os dados que saíram não aparecem mais aqui.";
  const lost = () => HttpResponse.error();

  it.each([
    ["a customer", { customer_leaves: true, property_leaves: false }, lost],
    ["a property", { customer_leaves: false, property_leaves: true }, lost],
    ["a customer, and the second try is refused", { customer_leaves: true, property_leaves: false }, () => refuse(409, "conflict")],
  ])("without an answer, takes away what left when the deal stays: %s", async (_, leaves, answer) => {
    deal = { ...openDeal, hold: { ...hold, ...leaves, deal_leaves: false } };
    answers.push(() => {
      deal = { ...openDeal, version: 5 };
      return answer();
    });
    open();
    await userEvent.click(await button());
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(`/negocios/${openDeal.id}`, { warning: released }),
    );
    expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
  });

  it.each([
    ["the deal stays", `/negocios/${openDeal.id}`, released, () => HttpResponse.json({ data: { ...openDeal, version: 5 } })],
    ["the deal is gone", "/negocios", "Não encontramos este negócio. Ele pode já ter saído da imobiliária.", () => refuse(404, "not_found")],
  ])("takes it away at the first reading that works, when the one after the lost answer fails too: %s", async (_, path, warning, read) => {
    answers.push(lost);
    const { client } = open();
    const pressed = await button();
    server.use(http.get("*/api/deals/:id", lost));
    await userEvent.click(pressed);
    await confirm();
    expect(await screen.findByText(unsure)).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
    server.use(http.get("*/api/deals/:id", read));
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal", openDeal.id] }));
    expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(path, { warning });
  });

  it("stays, with the doubt, when the deal is read again and is still held", async () => {
    answers.push(lost);
    open();
    await userEvent.click(await button());
    await confirm();
    expect(await screen.findByText(unsure)).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
    expect(await button()).toHaveAttribute("aria-disabled", "false");
  });

  it("goes back to the board when only the deal left, without an answer", async () => {
    deal = { ...openDeal, hold: { ...hold, customer_leaves: false } };
    answers.push(() => {
      server.use(http.get("*/api/deals/:id", () => refuse(404, "not_found")));
      return HttpResponse.error();
    });
    open();
    await userEvent.click(await button());
    await confirm();
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/negocios"));
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("is only for who manages the account", async () => {
    open(assistant);
    expect(await screen.findByText(/^Retido até o fim/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Liberar/ })).not.toBeInTheDocument();
  });
});

describe("what is missing", () => {
  it("names no data and opens no record for who came in only through the deal", async () => {
    deal = {
      ...openDeal,
      parties: openDeal.parties.map((party) => ({ ...party, access: party.is_main ? "deal" : "full" })),
      missing: { deal: [], contacts: [{ ...bia, fields: ["restricted"] }] },
    };
    open();
    const text = "Falta dado do cliente. Fale com quem o atende.";
    const missing = await section("Falta para fechar");
    expect(missing).toHaveTextContent(text);
    const parties = await section("Participantes");
    expect(parties).toHaveTextContent(text);
    expect(within(parties).getByRole("link", { name: caio.name })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: bia.name })).not.toBeInTheDocument();
    for (const block of [missing, parties]) expect(block).not.toHaveTextContent(/CPF|CNPJ|RG/);
  });

  const leaves = (who: typeof bia): Schemas["DealDto"] => ({
    ...openDeal,
    parties: openDeal.parties.map((party) =>
      party.contact_id === who.contact_id ? { ...party, access: "deal", whatsapp: null, left_on: "2026-12-21" } : party,
    ),
    missing: { deal: [], contacts: [{ ...who, fields: ["restricted"] }] },
  });

  it("leads to where who left the agency is removed, and says it there without the way", async () => {
    deal = leaves(caio);
    open();
    const missing = await section("Falta para fechar");
    expect(missing).toHaveTextContent("Este cliente saiu da imobiliária. Para fechar, remova-o do negócio em Participantes.");
    const parties = await section("Participantes");
    expect(parties).toHaveTextContent("Este cliente saiu da imobiliária. Para fechar, remova-o do negócio.");
    expect(within(parties).queryByRole("button", { name: "Ver participantes" })).not.toBeInTheDocument();
    await press("Falta 1 item para fechar");
    await userEvent.click(within(missing).getByRole("button", { name: "Ver participantes" }));
    expect(screen.getByRole("heading", { name: "Participantes" })).toHaveFocus();
  });

  it("does not send to remove the main customer who left, whom the API lets nobody replace", async () => {
    deal = leaves(bia);
    open();
    for (const title of ["Falta para fechar", "Participantes"]) {
      const block = await section(title);
      expect(block).toHaveTextContent(
        "O cliente principal saiu da imobiliária, e não dá para colocar outro no lugar dele. Para vender a outra pessoa, crie um negócio novo.",
      );
      expect(block).not.toHaveTextContent(/remova-o|Fale com quem o atende/);
    }
    expect(screen.queryByText("Ver participantes")).not.toBeInTheDocument();
  });

  it("opens at the participants when the address asks for them", async () => {
    window.location.hash = "#participantes";
    onTestFinished(() => window.history.replaceState(null, "", window.location.pathname));
    open();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Participantes" })).toHaveFocus());
  });

  it("is collapsed before Documentação and leads to each field", async () => {
    open();
    const block = within(await section("Falta para fechar"));
    const toggle = block.getByRole("button", { name: "Faltam 4 itens para fechar" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(toggle);
    expect(block.getByRole("link", { name: `RG de ${bia.name}` })).toHaveAttribute(
      "href",
      `/clientes/${bia.contact_id}#documentos`,
    );
    expect(block.getByRole("link", { name: `Endereço de ${bia.name}` })).toHaveAttribute(
      "href",
      `/clientes/${bia.contact_id}#endereco`,
    );
    await userEvent.click(block.getByRole("button", { name: "Honorários" }));
    expect(await screen.findByLabelText("Honorários em reais")).toHaveFocus();
  });

  it("says before Documentação what to ask of who buys, without a click", async () => {
    open();
    expect(await screen.findByText(
      "Para fechar, você vai precisar do CPF, do RG e do endereço de quem compra. Peça quando a proposta for aceita.",
    )).toBeVisible();
  });

  it.each<[string, Contacts, string | undefined]>([
    ["only what is missing", [{ ...bia, fields: ["address"] }], "do endereço de quem"],
    ["who may be a company", [{ ...bia, fields: ["document", "address"] }], "do CPF ou CNPJ e do endereço de quem"],
    [
      "a person and who may be a company",
      [{ ...bia, fields: ["document", "rg"] }, { ...caio, fields: ["document"] }],
      "do CPF ou CNPJ e do RG de quem",
    ],
    ["nothing to who may not know what", [{ ...bia, fields: ["restricted"] }], undefined],
    ["nothing when the people are complete", [], undefined],
  ])("asks before for %s", (_, contacts, text) => {
    if (text) expect(askBefore(contacts)).toContain(`precisar ${text} compra`);
    else expect(askBefore(contacts)).toBeUndefined();
  });

  it("is open from Documentação on, or when that stage was removed", async () => {
    deal = { ...openDeal, stage_id: "documentacao" };
    const { unmount } = open();
    const link = { name: `CPF de ${bia.name}` };
    expect(await screen.findByRole("link", link)).toBeVisible();
    expect(screen.queryByText(/você vai precisar/)).not.toBeInTheDocument();
    unmount();
    deal = { ...openDeal, stage_id: "novo" };
    server.use(
      http.get("*/api/stages", () => HttpResponse.json({ data: stages.filter(({ kind }) => kind !== "documentation") })),
    );
    open();
    expect(await screen.findByRole("link", link)).toBeVisible();
  });

  it("asks for help with the documents of who cannot see them, and celebrates when done", async () => {
    deal = { ...openDeal, stage_id: "documentacao" };
    const { unmount } = open(assistant);
    expect(await screen.findByText("Peça a quem tem acesso aos documentos.")).toBeVisible();
    expect(screen.queryByRole("link", { name: /^CPF/ })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^Endereço/ })).toBeInTheDocument();
    unmount();
    deal = { ...deal, missing: { deal: [], contacts: [] } };
    open(assistant);
    expect(await screen.findByText("Tudo pronto para fechar.")).toBeInTheDocument();
  });
});

describe("saving a part", () => {
  it("calculates the fee both ways and sends only the one that was typed", async () => {
    open();
    await press("Editar Imóvel e valores");
    const amount = await screen.findByLabelText("Honorários em reais");
    const percentage = screen.getByLabelText("Honorários em %");
    expect(amount).toHaveAccessibleDescription("Calculado");
    const value = screen.getByLabelText("Valor em reais (opcional)");
    await userEvent.clear(value);
    await userEvent.type(value, "100000");
    await userEvent.tab();
    expect(amount).toHaveValue("2.600,00");
    expect(screen.getByText("Honorários recalculados: R$ 2.600,00.")).toBeInTheDocument();
    await userEvent.clear(amount);
    await userEvent.type(amount, "5000");
    await userEvent.tab();
    expect(percentage).toHaveValue("5");
    expect(percentage).toHaveAccessibleDescription("Calculado");
    await save(screen.getByRole("dialog"));
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(changes[0]).toMatchObject({ version: 4, value_cents: 10_000_000, fee: { amount_cents: 500_000 } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Editar Imóvel e valores" })).toHaveFocus());
  });

  it("stops saying the recalculated fee once the value is emptied", async () => {
    open();
    await press("Editar Imóvel e valores");
    const value = await screen.findByLabelText("Valor em reais (opcional)");
    await userEvent.clear(value);
    await userEvent.type(value, "100000");
    await userEvent.tab();
    expect(screen.getByText(/^Honorários recalculados/)).toBeInTheDocument();
    await userEvent.clear(value);
    await userEvent.tab();
    expect(screen.getByLabelText("Honorários em reais")).toHaveValue("");
    expect(screen.queryByText(/^Honorários recalculados/)).not.toBeInTheDocument();
  });

  it("refuses a fee above the value", async () => {
    open();
    await press("Editar Imóvel e valores");
    const amount = await screen.findByLabelText("Honorários em reais");
    await userEvent.clear(amount);
    await userEvent.type(amount, "350000,01");
    await save(screen.getByRole("dialog"));
    expect(await screen.findByText("Os honorários não podem passar do valor de venda.")).toBeInTheDocument();
    expect(changes).toEqual([]);
  });

  it("changes the due date without touching who is in charge", async () => {
    deal = { ...openDeal, due_on: businessDate(-1) };
    open();
    expect(within(await section("Responsáveis e data")).getByText("Atrasado")).toBeInTheDocument();
    await press("Editar Responsáveis e data");
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByRole("checkbox", { name: "Ana Exemplo (você)" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Hoje" }));
    await save(dialog);
    await waitFor(() => expect(changes).toEqual([{ version: 4, due_on: businessDate() }]));
  });

  it("shows what was saved after all once the sheet whose answer was lost goes away", async () => {
    server.use(
      http.patch("*/api/deals/:id", () => {
        deal = { ...deal, property_title: "Casa salva", version: deal.version + 1 };
        return HttpResponse.error();
      }),
    );
    open();
    await press("Editar Imóvel e valores");
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Título do imóvel (opcional)"), " 2");
    await save(dialog);
    expect(await within(dialog).findByText(/^Não deu para confirmar se foi salvo\. Verifique sua conexão/)).toBeInTheDocument();
    expect(screen.queryAllByText("Casa salva")).toHaveLength(0);
    await userEvent.keyboard("{Escape}");
    await press("Descartar");
    expect((await screen.findAllByText("Casa salva")).length).toBeGreaterThan(0);
  });

  it("says that it failed after being discarded", async () => {
    const { release, fail } = heldRequest();
    server.use(http.patch("*/api/deals/:id", fail));
    open();
    await press("Editar Imóvel e valores");
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Título do imóvel (opcional)"), " 2");
    await expectFailureAfterDiscarding(dialog, { title: "Editar Imóvel e valores", release });
  });

  it("never overwrites someone else's change", async () => {
    server.use(http.patch("*/api/deals/:id", () => refuse(409, "conflict"), { once: true }));
    open();
    await press("Editar Imóvel e valores");
    const dialog = await screen.findByRole("dialog");
    const title = () => within(dialog).getByLabelText("Título do imóvel (opcional)");
    expect(title()).toHaveAccessibleDescription(
      "Exemplo: Apartamento de 3 quartos, Setor Bueno. Não escreva nome de pessoa: este texto também aparece no Financeiro.",
    );
    await userEvent.type(title(), " 2");
    await save(dialog);
    const reload = await within(dialog).findByRole("button", { name: "Recarregar" });
    deal = { ...openDeal, property_title: "Casa Atualizada", version: 9 };
    await userEvent.click(reload);
    await waitFor(() => expect(title()).toHaveValue("Casa Atualizada"));
    await save(dialog);
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(changes[0]).toMatchObject({ version: 9, property_title: "Casa Atualizada" });
  });

  it.each([
    [0, "0 dias"],
    [1, "1 dia"],
    [null, null],
  ])("shows how long a closed deal took only when it is known: %s", async (days_to_close, text) => {
    deal = { ...openDeal, stage_id: "fechado", closed_on: "2026-12-22", missing: null, days_to_close };
    open();
    const property = await section("Imóvel e valores");
    expect(property).toHaveTextContent("Data de fechamento");
    if (text) expect(within(property).getByText("Prazo total").closest("div")).toHaveTextContent(text);
    else expect(property).not.toHaveTextContent("Prazo total");
  });

  it("shows the closed deal when a page left open is refused", async () => {
    open();
    await press("Editar Imóvel e valores");
    const dialog = await screen.findByRole("dialog");
    server.use(
      http.patch("*/api/deals/:id", () => {
        deal = { ...openDeal, stage_id: "fechado", closed_on: "2026-12-22", missing: null, days_to_close: 84 };
        return refuse(409, "refused", null, "Este negócio está fechado.");
      }),
    );
    await save(dialog);
    expect(await screen.findByText(/^Negócio fechado em 22\/12\/2026\./)).toBeInTheDocument();
    expect(await screen.findByText("Este negócio está fechado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("84 dias")).toBeInTheDocument();
    for (const name of [/^Editar Imóvel/, "Adicionar participante", /^Alterar papel/, "Mover para"]) {
      expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    }
    expect(removeButtons()).toEqual([]);
    expect(screen.getByText("Para remover, reabra o negócio antes.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Editar Responsáveis e data" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Imóvel e valores" })).toHaveFocus());
  });

  it("writes the description in place and returns the focus", async () => {
    server.use(
      http.patch("*/api/deals/:id", async ({ request }) => {
        changes.push(await request.json());
        deal = { ...deal, version: 5, description: "Linha um\nLinha dois" };
        return answerDeal();
      }),
    );
    open();
    await press("Adicionar descrição");
    const field = await screen.findByRole("textbox", { name: "Descrição" });
    expect(field).toHaveFocus();
    await userEvent.type(field, "Linha um{Enter}Linha dois");
    await press("Cancelar");
    expect(await screen.findByText("Descartar o que você digitou?")).toBeInTheDocument();
    await press("Continuar editando");
    await press("Salvar");
    await waitFor(() => expect(changes).toEqual([{ version: 4, description: "Linha um\nLinha dois" }]));
    await waitFor(() => expect(screen.getByRole("button", { name: "Editar Descrição" })).toHaveFocus());
  });

  it("leaves the focus where the person went after writing when somebody else erases the description", async () => {
    server.use(
      http.patch("*/api/deals/:id", () => {
        deal = { ...deal, version: 5, description: "Linha um" };
        return answerDeal();
      }),
    );
    const { client } = open();
    await press("Adicionar descrição");
    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), "Linha um");
    await press("Salvar");
    await waitFor(() => expect(screen.getByRole("button", { name: "Editar Descrição" })).toHaveFocus());
    await userEvent.click(document.body);
    expect(document.body).toHaveFocus();
    deal = { ...deal, version: 6, description: null };
    await act(() => client.invalidateQueries({ queryKey: ["customers", "deal"] }));
    expect(await screen.findByRole("button", { name: "Adicionar descrição" })).toBeInTheDocument();
    expect(document.body).toHaveFocus();
  });

  it("keeps the description typed here when the other device changed it, and shows the other one", async () => {
    const changes: unknown[] = [];
    let isRefused = true;
    server.use(
      http.patch("*/api/deals/:id", async ({ request }) => {
        changes.push(await request.json());
        if (isRefused) return refuse(409, "Mudou", null, "conflict");
        return answerDeal();
      }),
    );
    open();
    await press("Adicionar descrição");
    const field = await screen.findByRole("textbox", { name: "Descrição" });
    await userEvent.type(field, "Texto do computador");
    await press("Salvar");
    const reload = await screen.findByRole("button", { name: "Recarregar" });
    expect(reload).toHaveAccessibleDescription("O que você digitou continua aqui.");
    deal = { ...deal, version: 9, description: "Texto do celular" };
    await userEvent.click(reload);
    expect(await screen.findByText("Texto do celular")).toBeInTheDocument();
    expect(field).toHaveFocus();
    expect(field).toHaveValue("Texto do computador");
    expect(field).toHaveAccessibleDescription(/^Este texto mudou em outro lugar\./);
    // Still not saved: leaving asks.
    await press("Cancelar");
    expect(await screen.findByText("Descartar o que você digitou?")).toBeInTheDocument();
    await press("Continuar editando");
    isRefused = false;
    await press("Salvar");
    await waitFor(() => expect(changes).toHaveLength(2));
    expect(changes[1]).toEqual({ version: 9, description: "Texto do computador" });
  });

  it("holds a link while the description was not saved", async () => {
    open();
    await press("Adicionar descrição");
    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), "Linha um");
    await userEvent.click(screen.getByRole("link", { name: "Negócios" }));
    expect(await screen.findByText("Descartar o que você digitou?")).toBeInTheDocument();
    expect(push).not.toHaveBeenCalled();
    await press("Descartar");
    expect(push).toHaveBeenCalledExactlyOnceWith("/negocios");
  });

  it("keeps the source of a lead that came from the site", async () => {
    deal = { ...openDeal, leads: [{ ...lead, source: "site" }] };
    const saved: unknown[] = [];
    server.use(
      http.patch("*/api/leads/:id", async ({ request, params }) => {
        saved.push(params.id, await request.json());
        return HttpResponse.json({ data: lead });
      }),
    );
    open();
    await press(/^Editar interesse recebido/);
    const dialog = await screen.findByRole("dialog", { name: "Editar interesse" });
    expect(within(dialog).queryByLabelText("Origem (opcional)")).not.toBeInTheDocument();
    await userEvent.type(within(dialog).getByLabelText("Parcela desejada em reais (opcional)"), "3500");
    await save(dialog);
    await waitFor(() => expect(saved).toHaveLength(2));
    expect(saved[0]).toBe(lead.id);
    expect(saved[1]).toMatchObject({ version: 2, down_payment_cents: 5_000_000, desired_installment_cents: 350_000 });
    expect(saved[1]).not.toHaveProperty("source");
  });

  it("accepts only an https link for the contract", async () => {
    open();
    await press("Editar link do contrato");
    const dialog = await screen.findByRole("dialog");
    const field = within(dialog).getByLabelText("Link do contrato (opcional)");
    await userEvent.type(field, "http://exemplo.com");
    await save(dialog);
    expect(await within(dialog).findByText("Use um link que comece com https://.")).toBeInTheDocument();
    await userEvent.clear(field);
    await userEvent.type(field, "https://exemplo.com/contrato");
    await save(dialog);
    await waitFor(() => expect(changes).toEqual([{ version: 4, contract_url: "https://exemplo.com/contrato" }]));
  });
});

describe("parties", () => {
  const dora = { contact_id: "cliente-dora", name: "Dora Nova" };
  const add = async () => {
    await press("Adicionar participante");
    return screen.findByRole("dialog", { name: "Adicionar participante" });
  };

  it("registers a new customer once, even when the deal is refused, and keeps the order", async () => {
    let registered = 0;
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/contacts", () => {
        registered++;
        return HttpResponse.json({ data: { id: dora.contact_id, name: dora.name } }, { status: 201 });
      }),
      http.get("*/api/contacts", () => list([])),
      http.patch("*/api/deals/:id", () => refuse(409, "conflict"), { once: true }),
    );
    open();
    const dialog = await add();
    await userEvent.type(within(dialog).getByRole("searchbox"), "Dora");
    await userEvent.click(await within(dialog).findByRole("button", { name: "Cadastrar novo cliente" }, { timeout: 5000 }));
    await userEvent.type(within(dialog).getByLabelText("Nome"), " Nova");
    await userEvent.type(within(dialog).getByLabelText("WhatsApp"), "62999990001");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Outro comprador" }));
    await save(dialog);
    await userEvent.click(await within(dialog).findByRole("button", { name: "Recarregar" }));
    expect(await within(dialog).findByText(dora.name)).toBeInTheDocument();
    server.use(
      http.patch("*/api/deals/:id", async ({ request }) => {
        changes.push(await request.json());
        const party = { ...openDeal.parties[1]!, ...dora, role: "co_buyer" as const };
        deal = { ...openDeal, version: 5, parties: [...openDeal.parties, party] };
        return answerDeal();
      }),
    );
    await userEvent.click(within(dialog).getByRole("radio", { name: "Outro comprador" }));
    await save(dialog);
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(registered).toBe(1);
    expect(changes[0]).toEqual({
      version: 4,
      parties: [
        { contact_id: bia.contact_id, role: "buyer" },
        { contact_id: caio.contact_id, role: "seller" },
        { contact_id: dora.contact_id, role: "co_buyer" },
      ],
    });
    await waitFor(() => expect(document.getElementById(`participante-${dora.contact_id}`)).toHaveFocus());
  });

  it("asks again who the new customer is after a lost answer, instead of registering twice", async () => {
    let registered = 0;
    server.use(
      http.post("*/api/contacts/matches", () =>
        HttpResponse.json({ data: [{ id: dora.contact_id, name: dora.name, whatsapp: "+5562999990001", reasons: ["name"] }] }),
      ),
      http.post("*/api/contacts", () => {
        registered++;
        return HttpResponse.error();
      }),
    );
    open();
    const dialog = await add();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar novo cliente" }));
    await userEvent.type(within(dialog).getByLabelText("Nome"), dora.name);
    await userEvent.type(within(dialog).getByLabelText("WhatsApp"), "62999990001");
    await save(dialog);
    await userEvent.click(await within(dialog).findByRole("button", { name: /cadastrar mesmo assim/ }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      /^Não deu para confirmar se o cliente foi cadastrado\. Verifique sua conexão e toque de novo em Salvar: se ele já estiver em Clientes, você verá o cadastro antes\.$/,
    );
    expect(within(dialog).queryByRole("button", { name: /^Usar este cadastro/ })).not.toBeInTheDocument();
    await save(dialog);
    expect(await within(dialog).findByRole("button", { name: /^Usar este cadastro/ })).toBeInTheDocument();
    expect(registered).toBe(1);
  });

  it("says where to check when the sheet was discarded before the lost answer", async () => {
    const { held, release } = heldRequest();
    server.use(
      http.post("*/api/contacts/matches", () => list([])),
      http.post("*/api/contacts", () => held.then(() => HttpResponse.error())),
    );
    open();
    const dialog = await add();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar novo cliente" }));
    await userEvent.type(within(dialog).getByLabelText("Nome"), dora.name);
    await userEvent.type(within(dialog).getByLabelText("WhatsApp"), "62999990001");
    await save(dialog);
    await within(dialog).findByRole("button", { name: "Salvando…" });
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    release();
    expect(
      await screen.findByText("O envio de “Novo cliente” pode ter sido salvo. Confira em Clientes antes de repetir."),
    ).toBeInTheDocument();
  });

  it("keeps the person typed for a new participant after a look at the search", async () => {
    server.use(http.get("*/api/contacts", () => list([])));
    open();
    const dialog = within(await add());
    await userEvent.click(dialog.getByRole("button", { name: "Cadastrar novo cliente" }));
    await userEvent.type(dialog.getByLabelText("Nome"), "Maria Souza");
    await userEvent.type(dialog.getByLabelText("WhatsApp"), "11912345678");
    const { value } = dialog.getByLabelText<HTMLInputElement>("WhatsApp");
    await userEvent.click(dialog.getByRole("button", { name: "Buscar cliente cadastrado" }));
    await userEvent.click(dialog.getByRole("button", { name: "Cadastrar novo cliente" }));
    expect(dialog.getByLabelText("Nome")).toHaveValue("Maria Souza");
    expect(value).not.toBe("");
    expect(dialog.getByLabelText("WhatsApp")).toHaveValue(value);
  });

  it("in an agency, asks who brought the new customer", async () => {
    const registered: unknown[] = [];
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/contacts", async ({ request }) => {
        registered.push(await request.json());
        return HttpResponse.json({ data: { id: dora.contact_id, name: dora.name } }, { status: 201 });
      }),
      http.get("*/api/contacts", () => list([])),
      http.patch("*/api/deals/:id", () => answerDeal()),
    );
    open(owner, undefined, "", "agency");
    const dialog = await add();
    await userEvent.type(within(dialog).getByRole("searchbox"), "Dora");
    await userEvent.click(await within(dialog).findByRole("button", { name: "Cadastrar novo cliente" }, { timeout: 5000 }));
    await userEvent.type(within(dialog).getByLabelText("Nome"), dora.name);
    await userEvent.type(within(dialog).getByLabelText("WhatsApp"), "62999990001");
    await save(dialog);
    expect(await within(dialog).findByText("Diga quem trouxe este cliente.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Eu trouxe" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Buscar cliente cadastrado" }));
    await userEvent.type(within(dialog).getByRole("searchbox"), "Dora");
    await userEvent.click(await within(dialog).findByRole("button", { name: "Cadastrar novo cliente" }, { timeout: 5000 }));
    expect(within(dialog).getByRole("radio", { name: "Eu trouxe" })).not.toBeChecked();
    for (const [label, value] of [["Nome", dora.name], ["WhatsApp", "62999990001"]] as const) {
      await userEvent.clear(within(dialog).getByLabelText(label));
      await userEvent.type(within(dialog).getByLabelText(label), value);
    }
    await userEvent.click(within(dialog).getByRole("radio", { name: "Eu trouxe" }));
    await save(dialog);
    await waitFor(() =>
      expect(registered).toEqual([{ name: dora.name, whatsapp: "+5562999990001", ownership: "me" }]),
    );
  });

  it("uses the record that already exists instead of registering again", async () => {
    server.use(
      http.get("*/api/contacts", () => list([{ id: bia.contact_id, name: bia.name, whatsapp: "+5562999990000", profiles: [] }])),
      http.post("*/api/contacts/matches", () =>
        HttpResponse.json({ data: [{ id: "cliente-dora", name: dora.name, whatsapp: "+5562999990001", reasons: ["whatsapp"] }] }),
      ),
    );
    open();
    const dialog = await add();
    await userEvent.type(within(dialog).getByRole("searchbox"), "Bia");
    expect(await within(dialog).findByText(/Já participa/)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: /Bia/ })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar novo cliente" }));
    await userEvent.type(within(dialog).getByLabelText("Nome"), "Dora");
    await userEvent.type(within(dialog).getByLabelText("WhatsApp"), "62999990001");
    await save(dialog);
    await userEvent.click(await within(dialog).findByRole("button", { name: /^Usar este cadastro/ }));
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(changes[0]).toMatchObject({
      parties: [{}, {}, { contact_id: "cliente-dora", role: "buyer" }],
    });
  });

  it("changes a role, refuses the 21st, and announces the new main customer", async () => {
    server.use(
      http.patch("*/api/deals/:id", async ({ request }) => {
        changes.push(await request.json());
        const [first, second] = openDeal.parties;
        deal = {
          ...openDeal,
          version: 5,
          parties: [
            { ...first!, role: "co_buyer", is_main: false },
            { ...second!, is_main: true },
          ],
        };
        return answerDeal();
      }),
    );
    open();
    await press(`Mais ações de ${bia.name}`);
    await press(`Alterar papel de ${bia.name}`);
    const dialog = await screen.findByRole("dialog", { name: `Papel de ${bia.name}` });
    await userEvent.click(within(dialog).getByRole("radio", { name: "Outro comprador" }));
    await save(dialog);
    expect(await screen.findByText(`${caio.name} agora é o cliente principal.`)).toBeInTheDocument();
    expect(changes[0]).toMatchObject({ parties: [{ role: "co_buyer" }, { role: "seller" }] });
    await waitFor(() => expect(screen.getByRole("button", { name: `Alterar papel de ${bia.name}` })).toHaveFocus());
  });

  it("stops at 20 people in the same role", async () => {
    const buyers = Array.from({ length: 20 }, (_, index) => ({
      ...openDeal.parties[0]!,
      contact_id: `comprador-${index}`,
      name: `Comprador ${index}`,
      is_main: index === 0,
    }));
    deal = { ...openDeal, parties: [...buyers, openDeal.parties[1]!] };
    open();
    await press(`Mais ações de ${caio.name}`);
    await press(`Alterar papel de ${caio.name}`);
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Comprador" }));
    await save(dialog);
    expect(await within(dialog).findByText("Este papel já tem o máximo de pessoas.")).toBeInTheDocument();
    expect(changes).toEqual([]);
  });

  it("removes one, but never the last", async () => {
    server.use(
      http.patch("*/api/deals/:id", async ({ request }) => {
        changes.push(await request.json());
        deal = { ...openDeal, version: 5, parties: openDeal.parties.slice(0, 1) };
        return answerDeal();
      }),
    );
    open();
    await press(`Mais ações de ${caio.name}`);
    await press(`Remover do negócio : ${caio.name}`);
    expect(await screen.findByText(`Remover ${caio.name} deste negócio?`)).toBeInTheDocument();
    await press("Remover");
    expect(await screen.findByText("O negócio precisa de pelo menos uma pessoa.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: 4, parties: [{ contact_id: bia.contact_id, role: "buyer" }] }]);
    expect(screen.queryByRole("button", { name: /^Remover do negócio/ })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Participantes" })).toHaveFocus());
  });

  describe("while the removal is being saved", () => {
    const saved = () => {
      deal = { ...openDeal, version: 5, parties: openDeal.parties.slice(0, 1) };
      return answerDeal();
    };
    const removeCaio = async (answer: () => Response = saved, parties = openDeal.parties) => {
      deal = { ...openDeal, parties };
      const { promise: held, resolve: release } = Promise.withResolvers<void>();
      server.use(
        http.patch("*/api/deals/:id", async () => {
          await held;
          return answer();
        }),
      );
      const { client } = (openRowsWhenShown("Ver tudo"), renderSignedIn(
        <NuqsTestingAdapter hasMemory>
          <main tabIndex={-1}>
            <DealPage id={openDeal.id} />
          </main>
          <Toaster />
        </NuqsTestingAdapter>,
        owner,
      ));
      await press(`Mais ações de ${caio.name}`);
      await press(`Remover do negócio : ${caio.name}`);
      await press("Remover");
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      return { client, release };
    };
    const readAgainWith = async (client: QueryClient, parties: typeof openDeal.parties) => {
      deal = { ...openDeal, version: 9, parties };
      await act(() => client.invalidateQueries({ queryKey: ["customers", "deal"] }));
    };
    const isGone = () =>
      waitFor(() => expect(screen.queryByRole("link", { name: caio.name })).not.toBeInTheDocument());

    it("moves on from the page, where Safari leaves the focus of a click", async () => {
      const { release } = await removeCaio();
      screen.getByRole("main").focus();
      release();
      await waitFor(() => expect(screen.getByRole("heading", { name: "Participantes" })).toHaveFocus());
    });

    it("stays where the person went, also when the participants change later", async () => {
      const { client, release } = await removeCaio();
      const other = screen.getByRole("button", { name: "Adicionar participante" });
      other.focus();
      release();
      await isGone();
      expect(other).toHaveFocus();
      screen.getByRole("main").focus();
      await readAgainWith(client, openDeal.parties);
      expect(await screen.findByRole("link", { name: caio.name })).toBeInTheDocument();
      expect(screen.getByRole("main")).toHaveFocus();
    });

    it.each([
      [500, "error"],
      [409, "conflict"],
    ])("forgets the removal that failed with %i when the person is still there", async (status, code) => {
      const { client, release } = await removeCaio(() => refuse(status, code));
      release();
      await screen.findByText(status === 409 ? /mudou em outro lugar/ : /^Não deu para confirmar/);
      screen.getByRole("main").focus();
      await readAgainWith(client, openDeal.parties.slice(0, 1));
      await isGone();
      expect(screen.getByRole("main")).toHaveFocus();
    });

    it("does not promise the current version when the network went away before it was read", async () => {
      onTestFinished(() => onlineManager.setOnline(true));
      const { release } = await removeCaio(() => {
        onlineManager.setOnline(false);
        return refuse(409, "conflict");
      });
      release();
      expect(
        await screen.findByText("Este negócio mudou em outro lugar. Recarregue a página para ver a versão atual."),
      ).toBeInTheDocument();
    });

    it("goes to the title when the next one is gone too", async () => {
      const { release } = await removeCaio(() => {
        deal = { ...openDeal, version: 9, parties: openDeal.parties.slice(0, 1) };
        return refuse(409, "conflict");
      }, [openDeal.parties[0]!, openDeal.parties[1]!, { ...openDeal.parties[1]!, contact_id: "dora", name: "Dora Exemplo" }]);
      screen.getByRole("main").focus();
      release();
      await isGone();
      await waitFor(() => expect(screen.getByRole("heading", { name: "Participantes" })).toHaveFocus());
    });
  });
});

describe("checklist", () => {
  let items: Schemas["ChecklistItemDto"][];
  let sent: unknown[];
  const row = async (text: string) => (await screen.findByRole("checkbox", { name: text })).closest("li")!;

  beforeEach(() => {
    items = ["Matrícula", "Certidão", "Vistoria"].map((text, index) => ({ id: `item-${index}`, text, done: index === 0, version: 1 }));
    sent = [];
    server.use(
      http.get("*/api/deals/:id/checklist", () => HttpResponse.json({ data: items })),
      http.post("*/api/deals/:id/checklist", async ({ request }) => {
        const body = (await request.json()) as Schemas["RegisterChecklistItemBody"];
        sent.push(body);
        const item = { id: `novo-${sent.length}`, text: body.text, done: body.done ?? false, version: 1 };
        items = items.toSpliced((body.position ?? items.length + 1) - 1, 0, item);
        return HttpResponse.json({ data: item }, { status: 201 });
      }),
      http.patch("*/api/deals/:id/checklist/:item", async ({ request, params }) => {
        const { position, version, ...change } = (await request.json()) as Schemas["UpdateChecklistItemBody"];
        const before = items.find(({ id }) => id === params.item)!;
        sent.push({ version, position, ...change });
        if (before.version !== version) return refuse(409, "conflict");
        const item = { ...before, ...change, version: position ? version : version + 1 };
        const others = items.filter(({ id }) => id !== item.id);
        items = position ? others.toSpliced(position - 1, 0, item) : items.map((old) => (old.id === item.id ? item : old));
        return HttpResponse.json({ data: item });
      }),
      http.delete("*/api/deals/:id/checklist/:item", ({ params }) => {
        const item = items.find(({ id }) => id === params.item);
        items = items.filter((other) => other !== item);
        return HttpResponse.json({ data: item });
      }),
    );
  });

  it("ticks at once, twice in a row without a conflict", async () => {
    open();
    const box = await screen.findByRole("checkbox", { name: "Certidão" });
    expect(screen.getByText("1 de 3")).toBeInTheDocument();
    await userEvent.click(box);
    await userEvent.click(box);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent).toMatchObject([{ version: 1, done: true }, { version: 2, done: false }]);
    await waitFor(() => expect(box).not.toBeChecked());
    expect(screen.queryByText(/mudou em outro lugar/)).not.toBeInTheDocument();
  });

  it("goes back when the tick fails", async () => {
    server.use(http.patch("*/api/deals/:id/checklist/:item", () => refuse(422, "error", null, "Não deu.")));
    open();
    const box = await screen.findByRole("checkbox", { name: "Certidão" });
    await userEvent.click(box);
    expect(await screen.findByText("Não deu.")).toBeInTheDocument();
    await waitFor(() => expect(box).not.toBeChecked());
  });

  it("adds with Enter and keeps the focus", async () => {
    open();
    const field = await screen.findByLabelText("Novo item");
    await userEvent.type(field, "{Enter}");
    expect(await screen.findByText("Escreva o item.")).toBeInTheDocument();
    await userEvent.type(field, "Laudo{Enter}");
    expect(await screen.findByRole("checkbox", { name: "Laudo" })).toBeInTheDocument();
    await waitFor(() => expect(field).toHaveValue(""));
    expect(field).toHaveFocus();
    expect(sent).toEqual([{ text: "Laudo" }]);
  });

  it.each([
    ["was saved", true],
    ["was not saved", false],
  ])("asks to check the list when the answer of a new item was lost and it %s", async (_what, isSaved) => {
    server.use(
      http.post("*/api/deals/:id/checklist", async ({ request }) => {
        const { text } = (await request.json()) as Schemas["RegisterChecklistItemBody"];
        if (isSaved) items = [...items, { ...items[0]!, id: "novo", text }];
        return HttpResponse.error();
      }),
    );
    open();
    const field = await screen.findByLabelText("Novo item");
    await userEvent.type(field, "Laudo{Enter}");
    const unsure = "Não deu para confirmar se o item foi adicionado. Verifique sua conexão e confira o checklist do negócio antes de repetir.";
    expect(await screen.findByText(unsure)).toBeInTheDocument();
    expect(screen.queryAllByRole("checkbox", { name: "Laudo" })).toHaveLength(isSaved ? 1 : 0);
    expect(field).toHaveValue("Laudo");
  });

  it("asks to check the list when the answer of the undoing was lost", async () => {
    server.use(http.post("*/api/deals/:id/checklist", () => refuse(500)));
    open();
    await userEvent.click(within(await row("Vistoria")).getByRole("button", { name: "Remover Vistoria" }));
    await userEvent.click(await screen.findByRole("button", { name: "Desfazer" }));
    expect(await screen.findByText("Não deu para confirmar se o item “Vistoria” voltou. Confira o checklist do negócio.")).toBeInTheDocument();
  });

  const doubtOfChange = "Não deu para confirmar se a mudança em “Certidão” foi feita. Confira o checklist do negócio antes de repetir.";

  it.each(["tick", "move", "rename", "remove"])("never says that it failed when the answer was lost to %s, until the same is answered", async (action) => {
    const failing = vi.spyOn(toast, "error");
    let isLost = true;
    const lose = () => (isLost ? refuse(500) : undefined);
    server.use(http.patch("*/api/deals/:id/checklist/:item", lose), http.delete("*/api/deals/:id/checklist/:item", lose));
    open();
    const doIt = async (item: string) => {
      if (action === "tick") return userEvent.click(await screen.findByRole("checkbox", { name: item }));
      if (action === "move") return press(`Subir ${item}`);
      if (action === "remove") return press(`Remover ${item}`);
      if (!screen.queryByLabelText("Texto do item")) await press(`Editar ${item}`);
      await userEvent.type(await screen.findByLabelText("Texto do item"), "!{Enter}");
    };
    await doIt("Certidão");
    expect(await screen.findByText(doubtOfChange)).toBeInTheDocument();
    expect(failing).toHaveBeenCalledExactlyOnceWith(doubtOfChange, expect.objectContaining({ duration: Infinity }));
    isLost = false;
    await userEvent.type(screen.getByLabelText("Novo item"), "Laudo{Enter}");
    expect(await screen.findByRole("checkbox", { name: "Laudo" })).toBeInTheDocument();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getByText(doubtOfChange)).toBeInTheDocument();
    await doIt("Certidão");
    await waitFor(() => expect(screen.queryByText(doubtOfChange)).not.toBeInTheDocument());
  });

  it.each(["move", "remove"])("still says that it may have been done when the next try to %s is refused because the item changed", async (action) => {
    let answers = 0;
    const answer = () => (++answers === 1 ? refuse(500) : refuse(409, "conflict"));
    server.use(http.patch("*/api/deals/:id/checklist/:item", answer), http.delete("*/api/deals/:id/checklist/:item", answer));
    open();
    for (const times of [1, 2]) {
      await press(action === "move" ? "Subir Certidão" : "Remover Certidão");
      await waitFor(() => expect(answers).toBe(times));
      await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
      expect(await screen.findByText(doubtOfChange)).toBeInTheDocument();
    }
    expect(screen.queryByText(/mudou em outro lugar/)).not.toBeInTheDocument();
  });

  it.each(["tick", "rename"])("says nothing of a lost answer to %s when the list read again has the change", async (action) => {
    server.use(
      http.patch("*/api/deals/:id/checklist/:item", async ({ request, params }) => {
        const { version, ...change } = (await request.json()) as Schemas["UpdateChecklistItemBody"];
        items = items.map((item) => (item.id === params.item ? { ...item, ...change, version: version + 1 } as typeof item : item));
        return HttpResponse.error();
      }),
    );
    open();
    if (action === "tick") {
      await userEvent.click(await screen.findByRole("checkbox", { name: "Certidão" }));
      await waitFor(() => expect(items.find(({ text }) => text === "Certidão")).toMatchObject({ done: true }));
    } else {
      await press("Editar Certidão");
      await userEvent.type(await screen.findByLabelText("Texto do item"), " final{Enter}");
      await waitFor(() => expect(screen.queryByLabelText("Texto do item")).not.toBeInTheDocument());
    }
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    if (action === "tick") expect(screen.getByRole("checkbox", { name: "Certidão" })).toBeChecked();
    else expect(screen.getByRole("checkbox", { name: "Certidão final" })).toBeInTheDocument();
    expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
  });

  it("offers to undo a removal without an answer when the list says that the item is gone", async () => {
    server.use(
      http.delete("*/api/deals/:id/checklist/:item", () => {
        items = items.filter(({ text }) => text !== "Certidão");
        return HttpResponse.error();
      }),
    );
    open();
    await press("Remover Certidão");
    expect(await screen.findByText("Item removido.")).toBeInTheDocument();
    expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
    await waitFor(async () => expect(await row("Vistoria")).toHaveFocus());
    await press("Desfazer");
    expect(await screen.findByRole("checkbox", { name: "Certidão" })).toBeInTheDocument();
    expect(sent.at(-1)).toEqual({ text: "Certidão", done: false, position: 2 });
  });

  it("keeps the doubt of a new item after another change, until one is added", async () => {
    let isLost = true;
    server.use(http.post("*/api/deals/:id/checklist", () => (isLost ? refuse(500) : undefined)));
    open();
    const field = await screen.findByLabelText("Novo item");
    await userEvent.type(field, "Laudo{Enter}");
    const doubt = "Não deu para confirmar se o item foi adicionado. Confira o checklist do negócio antes de repetir.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    isLost = false;
    await userEvent.click(screen.getByRole("checkbox", { name: "Vistoria" }));
    await waitFor(() => expect(sent).toHaveLength(1));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getByText(doubt)).toBeInTheDocument();
    await userEvent.type(field, "{Enter}");
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it("moves, renames, removes and undoes in the same place", async () => {
    open();
    await userEvent.click(within(await row("Vistoria")).getByRole("button", { name: "Subir Vistoria" }));
    expect(await screen.findByText("Vistoria, posição 2 de 3.")).toBeInTheDocument();
    await userEvent.click(within(await row("Vistoria")).getByRole("button", { name: "Editar Vistoria" }));
    const field = await screen.findByLabelText("Texto do item");
    await userEvent.type(field, " final{Enter}");
    await waitFor(async () =>
      expect(within(await row("Vistoria final")).getByRole("button", { name: "Editar Vistoria final" })).toHaveFocus(),
    );
    await userEvent.click(within(await row("Vistoria final")).getByRole("button", { name: "Remover Vistoria final" }));
    await waitFor(() => expect(screen.queryByRole("checkbox", { name: "Vistoria final" })).not.toBeInTheDocument());
    await waitFor(async () => expect(await row("Certidão")).toHaveFocus());
    (await screen.findByRole("button", { name: "Desfazer" })).focus();
    await userEvent.keyboard("{Enter}");
    expect(await row("Certidão")).toHaveFocus();
    expect(await screen.findByRole("checkbox", { name: "Vistoria final" })).toBeInTheDocument();
    expect(sent.at(-1)).toEqual({ text: "Vistoria final", done: false, position: 2 });
    expect(items.map(({ text }) => text)).toEqual(["Matrícula", "Vistoria final", "Certidão"]);
  });

  it("returns the focus of a rename and of a move when a frame comes before the redraw", async () => {
    drawFramesEarly();
    open();
    await press("Editar Vistoria");
    await userEvent.type(await screen.findByLabelText("Texto do item"), " final{Enter}");
    await waitFor(() => expect(screen.getByRole("button", { name: "Editar Vistoria final" })).toHaveFocus());
    await press("Subir Vistoria final");
    expect(await screen.findByText("Vistoria final, posição 2 de 3.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Subir Vistoria final" })).toHaveFocus());
  });

  it("leaves the focus where the person went while the item was saved", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(http.patch("*/api/deals/:id/checklist/:item", () => held.then(() => HttpResponse.json({ data: items[2] }))));
    open();
    await press("Editar Vistoria");
    await userEvent.type(await screen.findByLabelText("Texto do item"), " final{Enter}");
    const other = screen.getByLabelText("Novo item");
    await userEvent.click(other);
    release();
    await screen.findByRole("button", { name: "Editar Vistoria" });
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(other).toHaveFocus();
  });

  it("never renames over someone else's change, even after the list reloads", async () => {
    open();
    await press("Editar Certidão");
    const field = await screen.findByLabelText("Texto do item");
    items = items.map((item) => (item.id === "item-1" ? { ...item, text: "Certidão da Bia", version: 2 } : item));
    await userEvent.click(screen.getByRole("checkbox", { name: "Vistoria" }));
    await screen.findByText("2 de 3");
    await waitFor(() => expect(sent).toHaveLength(1));
    window.dispatchEvent(new Event("visibilitychange"));
    await new Promise((resolve) => setTimeout(resolve, 300));
    await userEvent.clear(field);
    await userEvent.type(field, "Certidão da Ana{Enter}");
    expect(await screen.findByText(/mudou em outro lugar/)).toBeInTheDocument();
    expect(sent.at(-1)).toEqual({ text: "Certidão da Ana", version: 1 });
    expect(await screen.findByRole("checkbox", { name: "Certidão da Bia" })).toBeInTheDocument();
  });

  it("renames right after its own tick without a conflict", async () => {
    open();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Certidão" }));
    await press("Editar Certidão");
    await userEvent.type(await screen.findByLabelText("Texto do item"), " nova{Enter}");
    expect(await screen.findByRole("checkbox", { name: "Certidão nova" })).toBeChecked();
    expect(sent).toMatchObject([{ version: 1, done: true }, { version: 2, text: "Certidão nova" }]);
  });

  const lost = "Este item já foi removido. O que você digitou não foi salvo.";

  it.each(["tick", "move", "rename", "remove"])("goes on when someone else had already removed the item to %s", async (action) => {
    const gone = () => {
      items = items.filter(({ text }) => text !== "Certidão");
      return refuse(404, "not_found");
    };
    server.use(http.patch("*/api/deals/:id/checklist/:item", gone), http.delete("*/api/deals/:id/checklist/:item", gone));
    open();
    if (action === "tick") await userEvent.click(await screen.findByRole("checkbox", { name: "Certidão" }));
    if (action === "move") await press("Subir Certidão");
    if (action === "remove") await press("Remover Certidão");
    if (action === "rename") {
      await press("Editar Certidão");
      await userEvent.type(await screen.findByLabelText("Texto do item"), " nova{Enter}");
    }
    expect(await screen.findByText(action === "rename" ? lost : "Este item já foi removido.")).toBeInTheDocument();
    await waitFor(async () => expect(await row("Vistoria")).toHaveFocus());
  });

  it.each(["list reloads", "text is saved"])("says that the text was lost when the item is found removed as the %s", async (when) => {
    open();
    await press("Editar Certidão");
    await userEvent.type(await screen.findByLabelText("Texto do item"), " nova");
    items = items.filter(({ text }) => text !== "Certidão");
    if (when === "text is saved") {
      server.use(http.patch("*/api/deals/:id/checklist/:item", () => refuse(404, "not_found")));
      await userEvent.keyboard("{Enter}");
    } else await userEvent.click(screen.getByRole("checkbox", { name: "Vistoria" }));
    expect(await screen.findByText(lost)).toBeInTheDocument();
    expect(screen.queryByLabelText("Texto do item")).not.toBeInTheDocument();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getAllByText(/^Este item já foi removido/)).toHaveLength(1);
  });

  it("says that the text was lost, in a notice that stays, when the item changed elsewhere", async () => {
    const warning = vi.spyOn(toast, "warning");
    server.use(http.patch("*/api/deals/:id/checklist/:item", () => refuse(409, "conflict")));
    open();
    await press("Editar Certidão");
    await userEvent.type(await screen.findByLabelText("Texto do item"), " nova{Enter}");
    const text = "Este item mudou em outro lugar. A lista já mostra a versão atual. O que você digitou não foi salvo.";
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(warning).toHaveBeenCalledExactlyOnceWith(text, expect.objectContaining({ duration: Infinity }));
    expect(screen.queryByLabelText("Texto do item")).not.toBeInTheDocument();
  });

  it("says nothing of a removed item when nothing was typed, nor when the page is left", async () => {
    const { unmount } = open();
    await press("Editar Certidão");
    await screen.findByLabelText("Texto do item");
    items = items.filter(({ text }) => text !== "Certidão");
    await userEvent.click(screen.getByRole("checkbox", { name: "Vistoria" }));
    await waitFor(() => expect(screen.queryByLabelText("Texto do item")).not.toBeInTheDocument());
    expect(screen.queryByText(/não foi salvo/)).not.toBeInTheDocument();
    const warning = vi.spyOn(toast, "warning");
    await press("Editar Vistoria");
    await userEvent.type(await screen.findByLabelText("Texto do item"), " final");
    unmount();
    expect(warning).not.toHaveBeenCalled();
  });

  it("goes to the title when the item someone else removed was the last", async () => {
    server.use(
      http.patch("*/api/deals/:id/checklist/:item", () => {
        items = items.slice(0, 2);
        return refuse(404, "not_found");
      }),
    );
    open();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Vistoria" }));
    await waitFor(() => expect(screen.queryByRole("checkbox", { name: "Vistoria" })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { name: "Checklist" })).toHaveFocus());
  });

  it("hides the field at 50 items", async () => {
    items = Array.from({ length: 50 }, (_, index) => ({ id: `${index}`, text: `Item ${index}`, done: false, version: 1 }));
    open();
    expect(await screen.findByText("A lista chegou a 50 itens.")).toBeInTheDocument();
    expect(screen.queryByLabelText("Novo item")).not.toBeInTheDocument();
  });
});

describe("comments and history", () => {
  it("saves a comment as a note of the deal, never in the future", async () => {
    const sent: Schemas["RegisterActivityBody"][] = [];
    server.use(
      http.post("*/api/activities", async ({ request }) => {
        sent.push((await request.json()) as Schemas["RegisterActivityBody"]);
        return HttpResponse.json({ data: {} }, { status: 201 });
      }),
    );
    open();
    const field = await screen.findByLabelText("Escreva um comentário");
    await press("Comentar");
    expect(await screen.findByText("Escreva o comentário.")).toBeInTheDocument();
    await userEvent.type(field, "Cliente gostou.");
    await press("Comentar");
    expect(await screen.findByText("Comentário salvo.")).toBeInTheDocument();
    expect(sent).toMatchObject([{ kind: "note", text: "Cliente gostou.", deal_id: openDeal.id, amount_cents: null }]);
    expect(Date.parse(sent[0]!.occurred_at)).toBeLessThanOrEqual(Date.now());
    await waitFor(() => expect(field).toHaveValue(""));
    expect(field).toHaveFocus();
  });

  it("repeats the code of a comment until it is saved, and the next one has its own", async () => {
    const codes: unknown[] = [];
    server.use(
      http.post("*/api/activities", async ({ request }) => {
        codes.push(((await request.json()) as Schemas["RegisterActivityBody"]).action_id);
        return codes.length === 1 ? HttpResponse.error() : HttpResponse.json({ data: {} }, { status: 201 });
      }),
    );
    open();
    const field = await screen.findByLabelText("Escreva um comentário");
    await userEvent.type(field, "Cliente gostou.");
    await press("Comentar");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /^Não deu para confirmar se foi salvo\. Verifique sua conexão e toque de novo em Comentar, sem mudar nada: não vai repetir\.$/,
    );
    await press("Comentar");
    await waitFor(() => expect(field).toHaveValue(""));
    await userEvent.type(field, "Cliente gostou.");
    await press("Comentar");
    await waitFor(() => expect(codes).toHaveLength(3));
    expect(codes).toEqual([expect.any(String), codes[0], expect.any(String)]);
    expect(codes[2]).not.toBe(codes[0]);
  });

  it("says of the next comment that it was not saved, once the one without an answer was", async () => {
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    let tries = 0;
    server.use(
      http.post("*/api/activities", async () => {
        tries += 1;
        if (tries === 1) return HttpResponse.error();
        if (tries === 2) return HttpResponse.json({ data: {} }, { status: 201 });
        await held;
        return refuse(409, "conflict");
      }),
    );
    const { client } = open();
    const field = await screen.findByLabelText("Escreva um comentário");
    await userEvent.type(field, "Cliente gostou.");
    await press("Comentar");
    await screen.findByRole("alert");
    await press("Comentar");
    await waitFor(() => expect(field).toHaveValue(""));
    await userEvent.type(field, "Outra visita.");
    await press("Comentar");
    await waitFor(() => expect(tries).toBe(3));
    server.use(http.get("*/api/deals/:id", () => refuse(404, "not_found")));
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal", openDeal.id] }));
    await waitFor(() => expect(field).not.toBeInTheDocument());
    answer();
    expect(await screen.findByText(changeNotSaved)).toBeInTheDocument();
    expect(screen.queryByText(/pode ter sido salvo/)).not.toBeInTheDocument();
  });

  it("says that the timeline is not up to date when a comment is lost and reading again fails too", async () => {
    let lost = false;
    server.use(
      http.get("*/api/deals/:id/timeline", () => (lost ? refuse(500) : list([]))),
      http.post("*/api/activities", () => {
        lost = true;
        return HttpResponse.error();
      }),
    );
    open();
    const comments = within(await section("Comentários e histórico"));
    await comments.findByText("Nada registrado ainda");
    await userEvent.type(comments.getByLabelText("Escreva um comentário"), "Cliente gostou.");
    await press("Comentar");
    expect(await comments.findByText("Não foi possível atualizar.")).toBeInTheDocument();
    expect(comments.getByText("Tentar novamente")).toBeInTheDocument();
  });

  it("says that the next actions are not up to date when reading them again fails too", async () => {
    let lost = false;
    server.use(
      http.get("*/api/follow-ups", () => (lost ? refuse(500) : list([]))),
      http.post("*/api/follow-ups", () => {
        lost = true;
        return HttpResponse.error();
      }),
    );
    open();
    const next = within(await section("Próxima ação"));
    await next.findByText("Nenhuma próxima ação.");
    await press("Novo follow-up");
    await userEvent.type(await screen.findByLabelText("O que fazer?"), "Ligar");
    await press("Amanhã");
    await screen.findByText(/\(você\)$/);
    await press("Salvar");
    expect(await next.findByText("Não foi possível atualizar.")).toBeInTheDocument();
    expect(next.getByText("Tentar novamente")).toBeInTheDocument();
  });

  it("offers the next follow-up of this deal after a conversation", async () => {
    const followUps: unknown[] = [];
    server.use(
      http.post("*/api/activities", () => HttpResponse.json({ data: {} }, { status: 201 })),
      http.post("*/api/follow-ups", async ({ request }) => {
        followUps.push(await request.json());
        return HttpResponse.json({ data: {} }, { status: 201 });
      }),
    );
    open();
    await section("Comentários e histórico");
    await press("Registrar contato");
    await press("Salvar");
    await press("Marcar follow-up");
    const sheet = within(await screen.findByRole("dialog", { name: "Novo follow-up" }));
    await userEvent.type(sheet.getByLabelText("O que fazer?"), "Enviar a proposta");
    await press("Amanhã");
    await sheet.findByText(/\(você\)$/);
    await press("Salvar");
    await waitFor(() => expect(followUps).toMatchObject([{ deal_id: deal.id, action: "Enviar a proposta" }]));
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar contato" })).toHaveFocus());
  });

  it("edits an entry with the version that was read", async () => {
    const changes: unknown[] = [];
    const entry = {
      id: "nota",
      type: "record",
      version: 3,
      kind: "note",
      text: "Gosta de varanda",
      occurred_at: "2026-12-01T15:00:00Z",
      can_edit: true,
    };
    server.use(
      http.get("*/api/deals/:id/timeline", () => list([entry])),
      http.put("*/api/activities/nota", async ({ request }) => {
        changes.push(await request.json());
        return HttpResponse.json({ data: {} });
      }),
    );
    open();
    await userEvent.click(await screen.findByRole("button", { name: /^Editar: / }));
    await userEvent.type(await screen.findByLabelText("Detalhes"), "!");
    await press("Salvar");
    expect(await screen.findByText("Registro salvo.")).toBeInTheDocument();
    expect(changes).toMatchObject([{ version: 3, text: "Gosta de varanda!" }]);
  });

  it.each([
    ["removed when it is not in the whole timeline", true],
    ["maybe removed when it is on a later page", false],
  ])("takes a record whose removal had no answer as %s", async (_, works) => {
    const entry = { type: "record", version: 1, kind: "note", occurred_at: "2026-12-01T15:00:00Z", can_edit: true };
    const note = { ...entry, id: "nota", text: "Gosta de varanda" };
    let isLost = false;
    server.use(
      http.get("*/api/deals/:id/timeline", ({ request }) => {
        const page = Number(new URL(request.url).searchParams.get("page"));
        if (!isLost) return list([note]);
        const data = page === 1 ? [{ ...entry, id: "outra", text: "Outra" }] : works ? [] : [note];
        return HttpResponse.json({ data, meta: { page, per_page: 100, total: 101 } });
      }),
      http.delete("*/api/activities/nota", () => {
        isLost = true;
        return HttpResponse.error();
      }),
    );
    open();
    await press(/^Remover: /);
    await press("Remover");
    const said = works
      ? "Registro removido."
      : "Não deu para confirmar se o registro de 01/12/2026 foi removido. Verifique sua conexão e confira a linha do tempo antes de repetir.";
    expect(await screen.findByText(said)).toBeInTheDocument();
  });

  it("keeps the sheet opened after a save that was left behind", async () => {
    let answer = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    const entry = { type: "record", version: 3, text: null, occurred_at: "2026-12-01T15:00:00Z", can_edit: true };
    server.use(
      http.get("*/api/deals/:id/timeline", () =>
        list([
          { ...entry, id: "visita", kind: "visit" },
          { ...entry, id: "ligacao", kind: "call" },
        ]),
      ),
      http.put("*/api/activities/visita", async () => {
        await answered;
        return HttpResponse.json({ data: {} });
      }),
    );
    open();
    await userEvent.click(await screen.findByRole("button", { name: /^Editar: Visita/ }));
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Primeiro");
    await press("Salvar");
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("button", { name: /^Editar: Ligação/ }));
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Segundo");
    answer();
    expect(await screen.findByText("Registro salvo.")).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Editar registro" })).toHaveAttribute("data-state", "open");
    expect(screen.getByLabelText("Detalhes (opcional)")).toHaveValue("Segundo");
  });

  it.each([
    ["a list on the phone", false],
    ["radios from md", true],
  ])("filters by type and offers to clear the filter, with %s", async (_, matches) => {
    const width = vi
      .spyOn(window, "matchMedia")
      .mockImplementation(() => Object.assign(new EventTarget(), { matches }) as MediaQueryList);
    onTestFinished(() => width.mockRestore());
    const asked: (string | null)[] = [];
    server.use(
      http.get("*/api/deals/:id/timeline", ({ request }) => {
        const { searchParams } = new URL(request.url);
        // Not the reading of the last contacts.
        if (!searchParams.has("per_page")) asked.push(searchParams.get("type"));
        return list([]);
      }),
    );
    open(owner, undefined, "?historico=mudancas");
    if (matches) expect(await screen.findByRole("radio", { name: "Mudanças" })).toBeChecked();
    else expect(await screen.findByRole("combobox", { name: "Mostrar" })).toHaveDisplayValue("Mudanças");
    await press("Limpar filtros");
    expect(await screen.findByText("Nada registrado ainda")).toBeInTheDocument();
    if (matches) await userEvent.click(screen.getByRole("radio", { name: "Comentários e contatos" }));
    else await userEvent.selectOptions(screen.getByRole("combobox", { name: "Mostrar" }), "Comentários e contatos");
    await waitFor(() => expect(asked).toEqual(["history", null, "record"]));
  });
});

describe("moving, ending and removing", () => {
  const EndingSheet = ({ ending, stage, onClose }: EndingRequest) => (
    <button type="button" onClick={() => onClose()}>
      {ending} {stage.name}
    </button>
  );

  it.each([
    ["goes back to the list when the deal left", true],
    ["stays when it did not", false],
  ])("%s with the sheet of an ending", async (_, hasLeft) => {
    const Leaving = ({ onClose }: EndingRequest) => <button onClick={() => onClose(hasLeft)}>Pronto</button>;
    open(owner, Leaving);
    await press("Fechar negócio");
    await press("Pronto");
    await waitFor(() => expect(replace.mock.calls).toEqual(hasLeft ? [["/negocios"]] : []));
    if (!hasLeft) await waitFor(() => expect(screen.getByRole("button", { name: "Fechar negócio" })).toHaveFocus());
  });

  it.each([
    ["goes back to the list when the deal leaves after the sheet closed", `/negocios/${openDeal.id}`, 1],
    ["leaves the person alone on another page", "/clientes", 0],
  ])("%s", async (_, path, times) => {
    const Leaving = ({ onLeft }: EndingRequest) => <button onClick={() => onLeft?.()}>Saiu</button>;
    open(owner, Leaving);
    await press("Fechar negócio");
    window.history.replaceState(null, "", path);
    onTestFinished(() => window.history.replaceState(null, "", "/"));
    await press("Saiu");
    expect(replace).toHaveBeenCalledTimes(times);
  });

  it("moves to another open stage, and shows no ending while nobody handles it", async () => {
    const moves: unknown[] = [];
    server.use(
      http.post("*/api/deals/:id/place", async ({ request }) => {
        moves.push(await request.json());
        deal = { ...openDeal, version: 5, stage_id: "documentacao" };
        return answerDeal();
      }),
    );
    open();
    await press("Mover para");
    const dialog = await screen.findByRole("dialog", { name: `Mover negócio de ${bia.name}` });
    expect(within(dialog).queryByRole("radio", { name: "Fechado" })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Papelada" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Mover" }));
    expect(await screen.findByText(`Negócio de ${bia.name} movido para Papelada.`)).toBeInTheDocument();
    expect(moves).toEqual([{ version: 4, stage_id: "documentacao", place: "first" }]);
    expect(screen.queryByRole("button", { name: "Fechar negócio" })).not.toBeInTheDocument();
  });

  it("hands closing and reopening to the sheet of W4, only with the permission", async () => {
    const { unmount } = open(owner, EndingSheet);
    await press("Fechar negócio");
    await press("close Fechado");
    await waitFor(() => expect(screen.getByRole("button", { name: "Fechar negócio" })).toHaveFocus());
    unmount();
    deal = { ...openDeal, stage_id: "fechado", closed_on: "2026-12-22", missing: null };
    const closed = open(owner, EndingSheet);
    await press("Reabrir");
    expect(await screen.findByRole("button", { name: "reopen Papelada" })).toBeInTheDocument();
    closed.unmount();
    open(assistant, EndingSheet);
    await screen.findByText(/^Negócio fechado em/);
    expect(screen.queryByRole("button", { name: "Reabrir" })).not.toBeInTheDocument();
  });

  it("shows the deal as it is when the sheet closes after an answer that was lost, and not under what was typed", async () => {
    deal = { ...openDeal, missing: { deal: [], contacts: [] } };
    let reads = 0;
    let lostAt = 0;
    server.use(
      http.get("*/api/deals/:id", () => {
        reads += 1;
        // The reading right after the lost answer is lost too.
        return reads === lostAt ? HttpResponse.error() : HttpResponse.json({ data: deal });
      }),
      http.post("*/api/deals/:id/close", () => {
        deal = { ...deal, version: 5, stage_id: "fechado", closed_on: "2026-12-22", missing: null };
        lostAt = reads + 1;
        return HttpResponse.error();
      }),
    );
    open(owner, RealEndingSheet);
    await press("Fechar negócio");
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(await within(dialog).findByLabelText("Título do imóvel"), " novo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar negócio" }));
    expect(await within(dialog).findByText(/^Não deu para confirmar se o negócio foi fechado/)).toBeInTheDocument();
    expect(reads).toBe(lostAt);
    expect(within(dialog).getByLabelText("Título do imóvel")).toHaveValue("Apartamento Exemplo novo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await press("Descartar");
    expect(await screen.findByText(/^Negócio fechado em/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Fechar negócio" })).not.toBeInTheDocument();
  });

  it("removes the deal and goes back to the board", async () => {
    let finish = () => {};
    const held = new Promise<void>((resolve) => (finish = resolve));
    server.use(http.delete("*/api/deals/:id", () => held.then(answerDeal)));
    open();
    await askRemoval();
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover negócio" }));
    await press("Removendo…");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    finish();
    expect(await screen.findByText("Negócio removido.")).toBeInTheDocument();
    expect(replace).toHaveBeenCalledWith("/negocios");
  });

  it.each([
    ["is gone", true],
    ["is still there", false],
  ])("reads the deal again when the answer of the removal is lost: it %s", async (_, isRemoved) => {
    server.use(
      http.delete("*/api/deals/:id", () => {
        if (isRemoved) server.use(http.get("*/api/deals/:id", () => refuse(404, "not_found")));
        return HttpResponse.error();
      }),
    );
    open();
    await askRemoval();
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover negócio" }));
    const gone = "Não encontramos este negócio. Ele pode já ter sido removido ou ter saído da sua lista.";
    const doubt = "Não deu para confirmar se o negócio foi removido. Verifique sua conexão e confira o negócio antes de repetir.";
    expect(await screen.findByText(isRemoved ? gone : doubt)).toBeInTheDocument();
    expect(replace).toHaveBeenCalledTimes(isRemoved ? 1 : 0);
  });

  it("keeps the doubt on screen for whoever left the page, until another try is answered", async () => {
    let fail = () => {};
    const held = new Promise<void>((resolve) => (fail = resolve));
    server.use(http.delete("*/api/deals/:id", () => held.then(() => HttpResponse.error()), { once: true }));
    open();
    await askRemoval();
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover negócio" }));
    await hidePage(true);
    fail();
    const doubt = /^Não deu para confirmar se o negócio foi removido\./;
    const notice = (await screen.findByText(doubt)).closest<HTMLElement>("[data-sonner-toast]")!;
    expect(within(notice).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    await hidePage(false);
    server.use(http.delete("*/api/deals/:id", () => answerDeal()));
    await askRemoval();
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover negócio" }));
    expect(await screen.findByText("Negócio removido.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it("shows that a participant left, although the answer was lost", async () => {
    server.use(
      http.patch("*/api/deals/:id", () => {
        deal = { ...openDeal, version: 5, parties: openDeal.parties.slice(0, 1) };
        return refuse(503, "internal");
      }),
    );
    open();
    await press(`Mais ações de ${caio.name}`);
    await press(`Remover do negócio : ${caio.name}`);
    await press("Remover");
    expect(
      await screen.findByText("Não deu para confirmar se a mudança foi feita. Confira o negócio antes de repetir."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: `Mais ações de ${caio.name}` })).not.toBeInTheDocument();
  });

  it("takes the doubt away when another try works", async () => {
    server.use(
      http.patch("*/api/deals/:id", () => refuse(503, "internal"), { once: true }),
      http.patch("*/api/deals/:id", () => {
        deal = { ...openDeal, version: 5, parties: openDeal.parties.slice(0, 1) };
        return HttpResponse.json({ data: deal });
      }),
    );
    open();
    await press(`Mais ações de ${caio.name}`);
    const remove = async () => {
      await press(`Remover do negócio : ${caio.name}`);
      await press("Remover");
    };
    await remove();
    const doubt = "Não deu para confirmar se a mudança foi feita. Confira o negócio antes de repetir.";
    await screen.findByText(doubt);
    await remove();
    expect(await screen.findByText("Participante removido do negócio.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it.each([
    ["was removed", 204, "Negócio removido."],
    ["is not found", 404, "Não encontramos este negócio. Ele pode já ter sido removido ou ter saído da sua lista."],
  ])("leaves whoever already left the page where they are when it %s", async (_, status, said) => {
    let finish = () => {};
    const held = new Promise<void>((resolve) => (finish = resolve));
    const answer = () => (status === 204 ? answerDeal() : refuse(404, "not_found"));
    server.use(http.delete("*/api/deals/:id", () => held.then(answer)));
    open();
    await askRemoval();
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover negócio" }));
    await hidePage(true);
    if (status === 404) server.use(http.get("*/api/deals/:id", () => refuse(404, "not_found")));
    finish();
    expect(await screen.findByText(said)).toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
  });

  it("does not say that it was removed when it is not there, and leaves nothing of it", async () => {
    const { client } = open();
    await askRemoval();
    const question = within(await screen.findByRole("alertdialog"));
    const gone = () => refuse(404, "not_found");
    server.use(http.delete("*/api/deals/:id", gone), http.get("*/api/deals/:id", gone));
    await userEvent.click(question.getByRole("button", { name: "Remover negócio" }));
    expect(await screen.findByText("Não encontramos este negócio. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
    expect(screen.queryByText("Negócio removido.")).not.toBeInTheDocument();
    expect(replace).toHaveBeenCalledWith("/negocios");
    expect(client.getQueryData(["customers", "deal", openDeal.id])).toBeUndefined();
  });
});

describe("a record the API does not give any more", () => {
  const unsaved = "O que você digitou não foi salvo.";
  const elsewhere = ["customers", "contact", "outro"];

  async function readAgain(status: number, code: string, types = true) {
    const { client } = open();
    await press("Editar Imóvel e valores");
    await screen.findByRole("dialog");
    if (types) await userEvent.type(within(screen.getByRole("dialog")).getByLabelText(/^Título do imóvel/), " de Tal");
    client.setQueryData(elsewhere, { name: "Leo Teste" });
    server.use(http.get("*/api/deals/:id", () => refuse(status, code)));
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal", openDeal.id] }));
    return client;
  }

  it.each([
    [404, "not_found", "Não encontramos este negócio"],
    [403, "forbidden", "Acesso não permitido"],
  ])("leaves nothing of it on the page (%s), says that the text was lost and goes to the title", async (status, code, title) => {
    const client = await readAgain(status, code);
    const heading = await screen.findByRole("heading", { level: 1, name: title });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(document.documentElement).not.toHaveTextContent(bia.name);
    expect(document.title).not.toContain(bia.name);
    expect(screen.getByRole("link", { name: "Ver negócios" })).toBeInTheDocument();
    expect(await screen.findByText(unsaved)).toBeInTheDocument();
    expect(client.getQueryData(elsewhere)).toBeUndefined();
    await waitFor(() => expect(heading).toHaveFocus());
  });

  it.each([
    ["Comentário", 500, "O envio de “Comentário” pode ter sido salvo. Confira antes de repetir."],
    ["Comentário", 422, unsaved],
    ["Descrição", 500, "O envio de “Descrição” pode ter sido salvo. Confira antes de repetir."],
    ["Descrição", 422, unsaved],
  ])("tells what became of what was typed on the page: %s, %s", async (name, status, said) => {
    server.use(
      http.post("*/api/activities", () => refuse(status, "internal")),
      http.patch("*/api/deals/:id", () => refuse(status, "internal")),
    );
    const { client } = open();
    if (name === "Descrição") await press("Adicionar descrição");
    const field = await screen.findByRole("textbox", { name: name === "Descrição" ? name : "Escreva um comentário" });
    await userEvent.type(field, "Visita");
    const form = within(field.closest("form") ?? document.body);
    await userEvent.click(form.getByRole("button", { name: name === "Descrição" ? "Salvar" : "Comentar" }));
    await waitFor(() => expect(form.getAllByRole("alert").length).toBeGreaterThan(0));
    server.use(http.get("*/api/deals/:id", () => refuse(404, "not_found")));
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal", openDeal.id] }));
    expect(await screen.findByText(said)).toBeInTheDocument();
    expect(document.querySelectorAll("[data-sonner-toast]")).toHaveLength(1);
  });

  it("tells of a comment without an answer and of the description that was only typed", async () => {
    server.use(http.post("*/api/activities", () => refuse(500, "internal")));
    const { client } = open();
    await userEvent.type(await screen.findByRole("textbox", { name: "Escreva um comentário" }), "Visita");
    await press("Comentar");
    await screen.findByRole("alert");
    await press("Adicionar descrição");
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Texto");
    server.use(http.get("*/api/deals/:id", () => refuse(404, "not_found")));
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal", openDeal.id] }));
    expect(
      await screen.findByText(
        "O envio de “Comentário” pode ter sido salvo. Confira antes de repetir. O que você digitou depois não foi salvo.",
      ),
    ).toBeInTheDocument();
  });

  it.each([
    { then: "nothing else is chosen", chosen: "Outro comprador", more: "" },
    { then: "another role is chosen", chosen: "Vendedor", more: " O que você digitou depois não foi salvo." },
  ])("does not leave the name of the participant in the notice, when $then", async ({ chosen, more }) => {
    server.use(http.patch("*/api/deals/:id", () => refuse(500, "internal")));
    const { client } = open();
    await press(`Mais ações de ${bia.name}`);
    await press(`Alterar papel de ${bia.name}`);
    const dialog = await screen.findByRole("dialog", { name: `Papel de ${bia.name}` });
    await userEvent.click(within(dialog).getByRole("radio", { name: "Outro comprador" }));
    await save(dialog);
    await within(dialog).findByRole("alert");
    await userEvent.click(within(dialog).getByRole("radio", { name: chosen }));
    server.use(http.get("*/api/deals/:id", () => refuse(404, "not_found")));
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal", openDeal.id] }));
    const said = `O envio de “Papel do participante” pode ter sido salvo. Confira antes de repetir.${more}`;
    expect(await screen.findByText(said)).toBeInTheDocument();
    expect(document.documentElement).not.toHaveTextContent(bia.name);
  });

  it("says nothing about text when none was typed", async () => {
    await readAgain(403, "forbidden", false);
    expect(await screen.findByRole("heading", { level: 1, name: "Acesso não permitido" })).toBeInTheDocument();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
  });

  it("keeps the page and the text while only the new terms are asked", async () => {
    await readAgain(403, "terms_outdated");
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(within(screen.getByRole("dialog")).getByLabelText(/^Título do imóvel/)).toHaveDisplayValue(/ de Tal$/);
    expect(screen.queryByText("Acesso não permitido")).not.toBeInTheDocument();
  });

  const readOnceMore = async (client: Awaited<ReturnType<typeof readAgain>>, answer: () => Response) => {
    server.use(http.get("*/api/deals/:id", answer));
    await act(() => client.refetchQueries({ queryKey: ["customers", "deal", openDeal.id] }));
  };

  it.each([
    ["403, then a failure", 403, "forbidden", () => refuse(500, "internal")],
    ["403, then new terms", 403, "forbidden", () => refuse(403, "terms_outdated")],
    ["404, then no network", 404, "not_found", () => HttpResponse.error()],
  ] as const)("does not bring it back after the refusal (%s)", async (_, status, code, next) => {
    const client = await readAgain(status, code);
    await waitFor(() => expect(client.getQueryData(["customers", "deal", openDeal.id])).toBeUndefined());
    await readOnceMore(client, next);
    expect(await screen.findByText("Não foi possível carregar este negócio.")).toBeInTheDocument();
    expect(document.documentElement).not.toHaveTextContent(bia.name);
    expect(document.title).not.toContain(bia.name);
    expect(client.getQueryData(["customers", "deal", openDeal.id])).toBeUndefined();
  });

  it("shows it again when the API gives it again", async () => {
    const client = await readAgain(403, "forbidden");
    await screen.findByRole("heading", { level: 1, name: "Acesso não permitido" });
    await readOnceMore(client, () => HttpResponse.json({ data: deal }));
    expect(await screen.findByRole("heading", { level: 1, name: bia.name })).toBeInTheDocument();
  });

  it("keeps the page and the text on a failure, and on a refusal that the API did not write", async () => {
    const client = await readAgain(500, "internal");
    await readOnceMore(client, () => HttpResponse.json({}, { status: 403 }));
    await readOnceMore(client, () => HttpResponse.json({}, { status: 404 }));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(client.getQueryData(elsewhere)).toBeDefined();
    expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
  });

  it("forgets the other pages once for each refusal", async () => {
    const client = await readAgain(403, "forbidden");
    await screen.findByRole("heading", { level: 1, name: "Acesso não permitido" });
    client.setQueryData(elsewhere, { name: "Leo Teste" });
    await readOnceMore(client, () => refuse(403, "forbidden"));
    await hidePage(true);
    await hidePage(false);
    expect(client.getQueryData(elsewhere)).toBeDefined();
  });

  it("only reads the lists again when the link is old", async () => {
    server.use(http.get("*/api/deals/:id", async () => {
      await new Promise((resolve) => setTimeout(resolve, 20));
      return refuse(404, "not_found");
    }));
    const { client } = open();
    client.setQueryData(elsewhere, { name: "Leo Teste" });
    expect(await screen.findByRole("heading", { level: 1, name: "Não encontramos este negócio" })).toBeInTheDocument();
    await waitFor(() => expect(client.getQueryState(elsewhere)?.isInvalidated).toBe(true));
    expect(client.getQueryData(elsewhere)).toBeDefined();
  });

  it("does not take the draft of the assistant for text of the page", async () => {
    const draft = document.createElement("form");
    draft.setAttribute("data-dirty", "true");
    document.body.append(draft);
    onTestFinished(() => draft.remove());
    await readAgain(403, "forbidden", false);
    await screen.findByRole("heading", { level: 1, name: "Acesso não permitido" });
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
  });

  it("stays as it is, with the focus where it was, while it reads again", async () => {
    const client = await readAgain(403, "forbidden", false);
    const link = await screen.findByRole("link", { name: "Ver negócios" });
    await waitFor(() => expect(client.getQueryData(["customers", "deal", openDeal.id])).toBeUndefined());
    await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
    link.focus();
    const { held, release } = heldRequest();
    server.use(http.get("*/api/deals/:id", () => held.then(() => refuse(403, "forbidden"))));
    let reading = Promise.resolve();
    await act(async () => {
      reading = client.refetchQueries({ queryKey: ["customers", "deal", openDeal.id] });
      await new Promise((resolve) => setTimeout(resolve, 20));
    });
    expect(client.isFetching({ queryKey: ["customers", "deal", openDeal.id] })).toBe(1);
    expect(screen.getByRole("heading", { level: 1, name: "Acesso não permitido" })).toBeInTheDocument();
    expect(link).toHaveFocus();
    release();
    await act(() => reading);
    expect(link).toHaveFocus();
  });

  it.each([
    ["only typed", undefined, 1, 0],
    ["saved meanwhile", () => HttpResponse.json({ data: deal }), 0, 0],
    ["refused by a failure meanwhile", () => refuse(500), 0, 1],
  ] as const)("says one thing of a sheet left behind that comes back without the record: %s", async (_, answer, losses, failures) => {
    const { client } = open();
    await press("Editar Imóvel e valores");
    await screen.findByRole("dialog");
    await userEvent.type(within(screen.getByRole("dialog")).getByLabelText(/^Título do imóvel/), " de Tal");
    await userEvent.tab();
    const { held, release } = heldRequest();
    if (answer) {
      server.use(http.patch("*/api/deals/:id", () => held.then(answer)));
      await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Salvar" }));
    }
    await hidePage(true);
    release();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    client.removeQueries({ queryKey: ["customers"], type: "inactive" });
    await hidePage(false);
    expect(await screen.findByRole("heading", { level: 1, name: bia.name })).toBeInTheDocument();
    expect(screen.queryAllByText(unsaved)).toHaveLength(losses);
    expect(screen.queryAllByText(/ pode ter sido salvo\. /)).toHaveLength(failures);
  });
});

it("shows that it is loading while the first reading waits for the network", async () => {
  onTestFinished(() => onlineManager.setOnline(true));
  onlineManager.setOnline(false);
  open();
  expect(await screen.findByText("Carregando…")).toBeInTheDocument();
  expect(screen.queryByText("Não foi possível atualizar.")).not.toBeInTheDocument();
});

describe("closed rows", () => {
  const show = (permissions = owner, EndingSheet?: React.ComponentType<EndingRequest>) =>
    renderSignedIn(
      <NuqsTestingAdapter hasMemory>
        <PageLeftBehind>
          <main>
            <DealPage id={openDeal.id} EndingSheet={EndingSheet} />
          </main>
        </PageLeftBehind>
        <Toaster />
      </NuqsTestingAdapter>,
      permissions,
    );
  const row = (name: string) => screen.findByRole("button", { name: new RegExp(`^${name}`), expanded: false });
  const typeAndClose = async (text: string) => {
    await userEvent.click(await row("Descrição"));
    await press("Adicionar descrição");
    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), text);
    const toggle = screen.getByRole("button", { name: /^Descrição/ });
    await userEvent.click(toggle);
    return toggle;
  };

  it("say what there is, never the fee, a name or the text", async () => {
    deal = { ...deal, value_cents: 45000000, fee: { percentage: "5.0000", amount_cents: 2250000, typed: "percentage" as const }, description: "Segredo" };
    show();

    expect(await row("Imóvel e valores")).toHaveAccessibleName(/450\.000,00$/);
    expect(await row("Descrição")).toHaveAccessibleName("Descrição Com texto");
    expect(await row("Participantes")).not.toHaveAccessibleName(/Bia|Caio/);
    for (const one of screen.getAllByRole("button", { expanded: false })) expect(one).not.toHaveAccessibleName(/22\.500|honorário|5%/i);
  });

  it("have no row of files without the permission to the documents", async () => {
    show(assistant);
    await row("Participantes");
    await userEvent.click(screen.getByRole("button", { name: "Abrir tudo" }));

    expect(screen.queryByRole("region", { name: "Arquivos" })).not.toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Arquivos" })).not.toBeInTheDocument();
  });

  it.each([[true, 1], [false, 0]])("with the templates of contracts turned on: %s, have %i row of them", async (isOn, rows) => {
    renderSignedIn(
      <NuqsTestingAdapter hasMemory>
        <DealPage id={openDeal.id} />
      </NuqsTestingAdapter>,
      assistant, "individual", false, false, false, undefined, undefined, isOn,
    );
    await row("Participantes");
    await userEvent.click(screen.getByRole("button", { name: "Abrir tudo" }));

    expect(screen.queryAllByRole("button", { name: "Preencher um modelo" })).toHaveLength(rows);
    expect(screen.queryAllByRole("option", { name: "Contratos e autorizações" })).toHaveLength(rows);
  });

  it("say nothing of the linked property to who does not see properties", async () => {
    deal = { ...deal, is_link_unavailable: true };
    show();

    expect(await row("Imóvel e valores")).not.toHaveAccessibleName(/disponível/);
  });

  it("read nothing again on the way back to the window while a typed description is in a closed row", async () => {
    const read = vi.spyOn(focusManager, "onFocus");
    onTestFinished(() => read.mockRestore());
    function Reading() {
      useReadingOnReturn();
      return null;
    }
    renderSignedIn(
      <NuqsTestingAdapter hasMemory>
        <main>
          <Reading />
          <DealPage id={openDeal.id} />
        </main>
      </NuqsTestingAdapter>,
      owner,
    );
    await userEvent.click(await row("Descrição"));
    await press("Adicionar descrição");
    fireEvent.focus(window);
    // With nothing typed it does read.
    expect(read).toHaveBeenCalledOnce();
    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), "Andar alto");
    await userEvent.click(screen.getByRole("button", { name: /^Descrição/ }));
    vi.setSystemTime(Date.now() + 120_000);

    fireEvent.focus(window);

    expect(read).toHaveBeenCalledOnce();
    expect(screen.getByDisplayValue("Andar alto")).not.toBeVisible();
  });

  it("open the description to go back to it, after the question about what was typed", async () => {
    // A deal that leaves with its broker: losing it asks first.
    deal = { ...openDeal, hold: { until: "2027-01-10", broker_name: "Davi Teste", customer_leaves: true, deal_leaves: true, leaves_outside_deal: false, property_leaves: false, leaving_contact_ids: [bia.contact_id] } };
    show([...owner, "deal:close"], () => <p>Folha aberta</p>);
    const toggle = await typeAndClose("Andar alto");
    expect(toggle).toHaveAccessibleName(/Texto não salvo/);

    await press("Mover para");
    const sheet = within(await screen.findByRole("dialog"));
    await userEvent.click(sheet.getByRole("radio", { name: "Perdido" }));
    await userEvent.click(sheet.getByRole("button", { name: "Mover" }));
    await press("Continuar editando");

    expect(toggle).toHaveAttribute("aria-expanded", "true");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveFocus());
  });

  it("open the description when saving it is refused after the row was closed", async () => {
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.patch("*/api/deals/:id", async () => {
        await held;
        return refuse(500);
      }),
    );
    show();
    await userEvent.click(await row("Descrição"));
    await press("Adicionar descrição");
    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), "Andar alto");
    await press("Salvar");
    const toggle = screen.getByRole("button", { name: /^Descrição/ });
    await userEvent.click(toggle);
    answer();

    await waitFor(() => expect(toggle).toHaveAttribute("aria-expanded", "true"));
  });

  it("lose the typed description of an erased participant also in a closed row, and say so", async () => {
    deal = { ...deal, description: "Fala da Bia" };
    const { client } = show();
    await userEvent.click(await row("Descrição"));
    await press("Editar Descrição");
    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), " e mais");
    await userEvent.click(screen.getByRole("button", { name: /^Descrição/ }));

    await hidePage(true);
    deal = { ...deal, description: null, parties: deal.parties.map((party) => ({ ...party, name: "Pessoa removida" })) };
    // The clock of the tests is stopped: the new reading has to be later than the leaving.
    vi.setSystemTime(Date.now() + 1000);
    await act(() => client.invalidateQueries());
    await hidePage(false);

    expect(await screen.findByText(/^Um participante deste negócio mudou\./)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByDisplayValue("Fala da Bia e mais")).not.toBeInTheDocument());
  });

  it("keep in sight only what was done and when, until the whole history is asked for", async () => {
    server.use(
      http.get("*/api/deals/:id/timeline", () =>
        list([{ id: "a1", type: "record", kind: "call", occurred_at: "2026-12-20T15:00:00Z", text: "Falou do preço", version: 1, can_edit: true, amount_cents: null }]),
      ),
    );
    show();

    const history = within(await screen.findByRole("region", { name: "Comentários e histórico" }));
    expect(await history.findByText("Ligação")).toBeVisible();
    expect(history.queryByText("Falou do preço")).not.toBeInTheDocument();

    await userEvent.click(history.getByRole("button", { name: "Ver tudo" }));

    expect(await history.findByText("Falou do preço")).toBeVisible();
    expect(history.getByRole("button", { name: "Ver só os últimos" })).toHaveFocus();
  });
});

