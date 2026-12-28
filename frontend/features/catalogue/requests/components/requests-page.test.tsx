import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, expect, it, vi } from "vitest";
import { catalogueKey, ownAddressKey, participationKey } from "@/lib/catalogue-keys";
import { server } from "@/test/server";
import { RequestsPage } from "./requests-page";
import { offerId, ownProperty, propertyId, received, refuse, renderCatalogue, sent, serveRequests } from "./test-support";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn(), replace: vi.fn() }), usePathname: () => "/imoveis/catalogo/pedidos" }));

const second = received({
  id: "0193e0a0-0000-7000-8000-000000000002",
  code: "IM-0050",
  asker_name: "Caio Inventado",
  property_title: "Casa, Centro",
});
const mark = "O proprietário concordou em mostrar o endereço a este corretor.";
const press = async (name: string | RegExp, inside: Pick<typeof screen, "findByRole"> = screen) =>
  userEvent.click(await inside.findByRole("button", { name }));
// The corner of every sheet has a "Fechar" of its own, after this one.
const close = async (sheet: Pick<typeof screen, "findAllByRole">) => userEvent.click((await sheet.findAllByRole("button", { name: "Fechar" }))[0]!);
const card = async (name: RegExp) => screen.findByRole("listitem", { name });

async function openRelease() {
  await press("Liberar endereço do IM-0042 para Bruno Inventado");
  const sheet = within(await screen.findByRole("dialog", { name: "Liberar endereço" }));
  await sheet.findByText("Rua Inventada, 10");
  return sheet;
}

// `useEarlyStep` holds the main button of each step for half a second.
async function next(sheet: Awaited<ReturnType<typeof openRelease>>, name: string) {
  const button = await sheet.findByRole("button", { name });
  await waitFor(() => expect(button).toBeEnabled());
  await userEvent.click(button);
}

async function fillRelease(sheet: Awaited<ReturnType<typeof openRelease>>) {
  await next(sheet, "Continuar");
  await userEvent.click(await sheet.findByRole("radio", { name: "15 dias" }));
  await next(sheet, "Continuar");
  await userEvent.click(await sheet.findByRole("checkbox", { name: mark }));
}

afterEach(() => window.history.replaceState(null, "", "/"));

it("releases only after showing what the other broker reads, the term and the mark, none of them chosen before", async () => {
  const api = serveRequests({ receivedOnes: [received(), second] });
  const { client } = renderCatalogue(<RequestsPage />);
  expect(await screen.findByRole("radio", { name: "Recebidos, 2 esperando" })).toBeChecked();
  const sheet = await openRelease();
  for (const line of ["Residencial Exemplo", "Setor Inventado, Goiânia (GO)", "CEP 74000-000"]) {
    expect(sheet.getByText(line)).toBeVisible();
  }
  expect(sheet.getByText("WhatsApp para parceiros: (62) 99999-1111")).toBeVisible();
  expect(document.body).not.toHaveTextContent("Chave com o porteiro");
  expect(JSON.stringify(client.getQueryCache().getAll().map(({ state }) => state.data))).not.toContain("Chave com o porteiro");

  await next(sheet, "Continuar");
  expect(await sheet.findByRole("heading", { name: "Por quanto tempo?" })).toHaveFocus();
  for (const radio of sheet.getAllByRole("radio")) expect(radio).not.toBeChecked();
  await next(sheet, "Continuar");
  expect(await sheet.findByText("Escolha por quanto tempo.")).toBeVisible();
  await userEvent.click(sheet.getByRole("radio", { name: "15 dias" }));
  await next(sheet, "Continuar");
  expect(sheet.getByRole("checkbox", { name: mark })).not.toBeChecked();
  await next(sheet, "Liberar");
  expect(await sheet.findByText("Confirme com o proprietário antes de liberar.")).toBeVisible();
  expect(api.written).toEqual([]);

  await userEvent.click(sheet.getByRole("checkbox", { name: mark }));
  await next(sheet, "Liberar");
  expect(await screen.findByText("Endereço liberado.")).toBeInTheDocument();
  expect(api.written).toEqual([{ action: "release", body: { version: 1, days: 15, owner_agreed_version: 1 } }]);
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(await card(/^IM-0050/)).toHaveFocus();
  expect(screen.queryByText(/IM-0042/)).not.toBeInTheDocument();
  // The address left with the sheet, and is nowhere else.
  await waitFor(() => expect(client.getQueryCache().find({ queryKey: ownAddressKey(propertyId) })).toBeUndefined());
  expect(document.body).not.toHaveTextContent("Rua Inventada");
  expect(document.title + window.location.href).not.toContain("Inventada");
});

it("says that completing an address cancels the request, and still lets it be released", async () => {
  serveRequests({ receivedOnes: [received()], property: { street: null } });
  renderCatalogue(<RequestsPage />);
  await press(/^Liberar endereço/);
  const sheet = within(await screen.findByRole("dialog", { name: "Liberar endereço" }));
  expect(await sheet.findByText(/Se você completar, este pedido é cancelado/)).toBeVisible();
  expect(sheet.getByRole("link", { name: "Completar (abre em nova aba)" })).toHaveAttribute("target", "_blank");
  await next(sheet, "Continuar");
  expect(await sheet.findByRole("heading", { name: "Por quanto tempo?" })).toBeVisible();
});

it("asks for nothing while the address could not be read", async () => {
  serveRequests({ receivedOnes: [received()] });
  server.use(http.get("*/api/properties/:id", () => refuse(500), { once: true }));
  renderCatalogue(<RequestsPage />);
  await press(/^Liberar endereço/);
  const sheet = within(await screen.findByRole("dialog", { name: "Liberar endereço" }));
  expect(await sheet.findByText("Não foi possível carregar o endereço do imóvel.")).toBeVisible();
  expect(sheet.queryByRole("button", { name: "Continuar" })).not.toBeInTheDocument();
  await press("Tentar novamente", sheet);
  expect(await sheet.findByText("Rua Inventada, 10")).toBeVisible();
});

it("with a request that ended in another tab, says it in place of the steps and reads the list again", async () => {
  const api = serveRequests({ receivedOnes: [received()] });
  renderCatalogue(<RequestsPage />);
  const sheet = await openRelease();
  await fillRelease(sheet);
  api.received = [received({ status: "withdrawn", version: 2 })];
  await next(sheet, "Liberar");
  expect(await sheet.findByText("Este pedido mudou. Veja a situação de agora.")).toBeVisible();
  expect(sheet.queryByRole("button", { name: "Liberar" })).not.toBeInTheDocument();
  await close(sheet);
  expect(await screen.findByText("Retirado por quem pediu")).toBeInTheDocument();
  expect(screen.queryByText("Endereço liberado.")).not.toBeInTheDocument();
});

it("releases once with a double press", async () => {
  const api = serveRequests({ receivedOnes: [received()] });
  renderCatalogue(<RequestsPage />);
  const sheet = await openRelease();
  await fillRelease(sheet);
  const button = await sheet.findByRole("button", { name: "Liberar" });
  await waitFor(() => expect(button).toBeEnabled());
  await userEvent.dblClick(button);
  expect(await screen.findByText("Endereço liberado.")).toBeInTheDocument();
  expect(api.written).toHaveLength(1);
});

it("does not release a request that expired with the sheet open", async () => {
  const api = serveRequests({ receivedOnes: [received()] });
  renderCatalogue(<RequestsPage />);
  const sheet = await openRelease();
  await fillRelease(sheet);
  api.received = [
    received({ status: "cancelled", end_cause: "date", expires_at: "2026-01-03T17:05:00Z", ended_at: "2026-01-03T17:06:00Z", version: 2 }),
  ];
  await next(sheet, "Liberar");
  expect(await sheet.findByText("Este pedido mudou. Veja a situação de agora.")).toBeVisible();
  await close(sheet);
  expect(await screen.findByText("Venceu sem resposta em 03/01/2026")).toBeInTheDocument();
  expect(screen.queryByText("Endereço liberado.")).not.toBeInTheDocument();
});

const newWhatsapp = () =>
  http.get("*/api/catalogue/participation", () =>
    HttpResponse.json({
      data: {
        ...{ is_open: true, is_blocked: false, missing: [], rules_version: 1, accepted_rules_version: 1 },
        ...{ has_offers: true, partner_whatsapp: "+5562999992222", version: 2 },
      },
    }),
  );
const newFloor = () => http.get("*/api/properties/:id", () => HttpResponse.json({ data: { ...ownProperty, floor: 4 } }));

it.each([
  ["WhatsApp", newWhatsapp, "WhatsApp para parceiros: (62) 99999-2222"],
  ["address", newFloor, "Bloco B, Unidade 302, Andar 4"],
])("asks to check again when the %s changed under the open sheet", async (_, change, line) => {
  const api = serveRequests({ receivedOnes: [received()] });
  const { client } = renderCatalogue(<RequestsPage />);
  const sheet = await openRelease();
  await fillRelease(sheet);
  server.use(change());
  await client.invalidateQueries({ queryKey: catalogueKey });
  expect(await sheet.findByText(/^O endereço ou o seu WhatsApp para parceiros mudou\./)).toBeVisible();
  expect(sheet.queryByRole("button", { name: "Liberar" })).not.toBeInTheDocument();
  await close(sheet);
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  const again = await openRelease();
  expect(again.getByText(line)).toBeVisible();
  expect(api.written).toEqual([]);
});

it("shows no WhatsApp read before the sheet opened, also when it cannot be read again", async () => {
  serveRequests({ receivedOnes: [received()] });
  const { client } = renderCatalogue(<RequestsPage />);
  client.setQueryData(participationKey, { partner_whatsapp: "+5562999993333" });
  server.use(http.get("*/api/catalogue/participation", () => refuse(500), { once: true }));
  await press(/^Liberar endereço/);
  const sheet = within(await screen.findByRole("dialog", { name: "Liberar endereço" }));
  expect(await sheet.findByText("Não foi possível carregar o endereço do imóvel.")).toBeVisible();
  expect(document.body).not.toHaveTextContent("99999-3333");
  await press("Tentar novamente", sheet);
  expect(await sheet.findByText("WhatsApp para parceiros: (62) 99999-1111")).toBeVisible();
});

it("after a lost answer, sends to the list, which already says what happened", async () => {
  const api = serveRequests({ receivedOnes: [received()] });
  renderCatalogue(<RequestsPage />);
  const sheet = await openRelease();
  await fillRelease(sheet);
  server.use(
    http.post(
      "*/api/catalogue/requests/:id/release",
      () => {
        api.received = [received({ status: "released", released_until: "2099-01-26", version: 2 })];
        return HttpResponse.error();
      },
      { once: true },
    ),
  );
  await next(sheet, "Liberar");
  expect(await sheet.findByText("Não deu para confirmar se o endereço foi liberado. Confira na lista antes de repetir.")).toBeVisible();
  expect(await screen.findByText("Liberado até 26/01/2099")).toBeInTheDocument();
  // A second try does not release twice.
  await next(sheet, "Liberar");
  expect(await sheet.findByText("Este pedido mudou. Veja a situação de agora.")).toBeVisible();
});

it("does not release after a question, and lands on the title when nobody else waits", async () => {
  const api = serveRequests({ receivedOnes: [received()] });
  renderCatalogue(<RequestsPage />);
  await press("Não liberar o endereço do IM-0042 para Bruno Inventado");
  const question = within(await screen.findByRole("alertdialog", { name: "Não liberar o endereço?" }));
  expect(question.getByText("Bruno Inventado vai ler só que não foi liberado, sem o motivo.")).toBeVisible();
  await press("Não liberar", question);
  expect(await screen.findByText("Endereço não liberado.")).toBeInTheDocument();
  expect(api.written).toEqual([{ action: "refuse", body: { version: 1 } }]);
  expect(await screen.findByText("Você não liberou em 28/12/2026")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { name: "Pedidos de endereço" })).toHaveFocus());
});

it("says the days that the address was opened, and ends the access", async () => {
  const opened_on = ["2026-12-29", "2026-12-27", "2026-12-28"];
  const api = serveRequests({ receivedOnes: [received({ status: "released", released_until: "2099-01-26", opened_on })] });
  renderCatalogue(<RequestsPage />);
  await press(/^Abriu o endereço.*em 27\/12\/2026 e mais 2 dias$/);
  expect(screen.getByText("29/12/2026")).toBeVisible();
  await press("Encerrar acesso de Bruno Inventado ao IM-0042");
  await press("Encerrar acesso", within(await screen.findByRole("alertdialog", { name: "Encerrar o acesso?" })));
  expect(await screen.findByText("Acesso encerrado em 10/01/2027")).toBeInTheDocument();
  expect(api.written).toEqual([{ action: "end", body: { version: 1 } }]);
  expect(screen.queryByRole("link", { name: /WhatsApp/ })).not.toBeInTheDocument();
});

it("a request whose date passed has no buttons, and one of a removed property has no link", async () => {
  serveRequests({
    receivedOnes: [
      received({ expires_at: "2026-01-03T17:05:00Z", asker_whatsapp: null }),
      received({ ...second, status: "cancelled", end_cause: "account_erased", ended_at: "2027-01-10T12:00:00Z", asker_whatsapp: null, is_asker_erased: true, property_id: null, property_title: null }),
    ],
  });
  renderCatalogue(<RequestsPage />, { searchParams: "?situacao=todos" });
  const expired = within(await card(/^IM-0042/));
  expect(expired.getByText("Venceu sem resposta em 03/01/2026")).toBeVisible();
  expect(expired.queryByRole("button")).not.toBeInTheDocument();
  const erased = within(await card(/^IM-0050$/));
  expect(erased.getByText("A conta deste corretor foi apagada. O nome e o CRECI continuam neste pedido, como registro.")).toBeVisible();
  expect(erased.queryByRole("link")).not.toBeInTheDocument();
});

it("among the sent ones, leads to the property to read the address, and never says why one is out", async () => {
  const api = serveRequests({
    sentOnes: [
      sent(),
      sent({ id: "liberado", code: "IM-0078", status: "released", released_until: "2099-01-26", captor_whatsapp: "+5562999991111" }),
      sent({ id: "fora", code: "IM-0079", status: "cancelled", ended_at: "2027-01-10T12:00:00Z", offer_id: null, captor: null }),
    ],
  });
  renderCatalogue(<RequestsPage />, { searchParams: "?ver=enviados&situacao=todos" });
  expect(await screen.findByRole("link", { name: "Ver endereço do IM-0078" })).toHaveAttribute("href", `/imoveis/catalogo/${offerId}`);
  expect(screen.getByRole("link", { name: "Falar com Ana Exemplo (abre em nova aba)" })).toHaveAttribute("href", "https://wa.me/5562999991111");
  const out = within(await card(/^IM-0079$/));
  expect(out.getByText("Este imóvel não está no catálogo para você agora.")).toBeVisible();
  expect(out.queryByRole("link")).not.toBeInTheDocument();
  await press("Retirar pedido do IM-0077");
  expect(await screen.findByText("Você retirou este pedido.")).toBeInTheDocument();
  expect(api.written).toEqual([{ action: "withdraw", body: { version: 1 } }]);
  // Reading the received ones marks them as seen: this side never does it.
  expect(api.lists.some((list) => list.includes("/received"))).toBe(false);
});

it("starts with who waits, shows all of them when nobody does, and lands on the one of the address", async () => {
  const answered = received({ status: "refused", answered_at: "2026-12-28T12:00:00Z" });
  const api = serveRequests({ receivedOnes: [answered] });
  window.history.replaceState(null, "", `/#pedido-${answered.id}`);
  renderCatalogue(<RequestsPage />);
  await waitFor(async () => expect(await card(/^IM-0042/)).toHaveFocus());
  expect(screen.getByRole("combobox", { name: "Situação" })).toHaveDisplayValue("Todos");
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Situação" }), "Liberados");
  expect(await screen.findByText("Nenhum pedido nesta situação")).toBeInTheDocument();
  await press("Ver todos");
  expect(await card(/^IM-0042/)).toBeInTheDocument();
  expect(api.lists.at(-1)).not.toContain("situation");
});

it.each([
  ["the title, where the page puts the focus", "heading", true],
  ["a field that the person chose", "textbox", false],
])("the card of the address and %s", async (_, role, moves) => {
  serveRequests({ receivedOnes: [received()] });
  window.history.replaceState(null, "", `/#pedido-${received().id}`);
  renderCatalogue(
    <>
      <h1 tabIndex={-1}>Imóveis</h1>
      <input aria-label="Busca" />
      <RequestsPage />
    </>,
  );
  const from = screen.getByRole(role, { name: /^(Imóveis|Busca)$/ });
  from.focus();
  const landed = await card(/^IM-0042/);
  await waitFor(() => expect(moves ? landed : from).toHaveFocus());
});

it("reads no request for who only looks", async () => {
  const api = serveRequests({ receivedOnes: [received()] });
  renderCatalogue(<RequestsPage />, { permissions: ["property:read"] });
  expect(screen.getByText("Só o titular ou um administrador da sua conta cuida dos pedidos de endereço.")).toBeInTheDocument();
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(api.lists).toEqual([]);
});
