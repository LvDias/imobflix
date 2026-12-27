import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { freezePage } from "@/components/shared/freeze-page";
import { offerKey } from "@/lib/catalogue-keys";
import { server } from "@/test/server";
import { notFound, offer, offerId, refuse, renderCatalogue, request, serveParticipation } from "../../shared/test-support";
import { OfferPage } from "./offer-page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn(), back: vi.fn(), replace: vi.fn() }) }));

const home = {
  released_until: "2099-01-26",
  street: "Rua Inventada",
  street_number: "123",
  unit: "804",
  district: "Setor Inventado",
  city: "Goiânia",
  state: "GO",
  zip_code: "74000000",
};
const released = { status: "released", released_until: "2099-01-26", captor_whatsapp: "+5562999991111" } as const;

let read: string[] = [];
server.events.on("request:start", ({ request: { url } }) => void read.push(new URL(url).pathname));

const serveOffer = (data?: Parameters<typeof offer>[0]) =>
  server.use(http.get("*/api/catalogue/offers/:id", () => HttpResponse.json({ data: offer(data) })));
const open = (permissions?: string[], id = offerId) => renderCatalogue(<OfferPage id={id} />, { permissions });
const addressTitle = () => screen.findByRole("heading", { level: 2, name: "Endereço completo" });

beforeEach(() => {
  read = [];
  serveParticipation();
  serveOffer();
});
afterEach(() => void vi.useRealTimers());

it("shows only what is filled, and who captured without a phone", async () => {
  open();
  expect(await screen.findByRole("heading", { level: 1, name: "Apartamento de 3 quartos, Setor Inventado" })).toBeInTheDocument();
  expect(screen.getByText(/^R\$\s650\.000,00$/)).toBeInTheDocument();
  expect(screen.getByText(/Condomínio R\$\s480,00 por mês · IPTU R\$\s1\.200,00 por ano/)).toBeInTheDocument();
  expect(screen.getByText("Atende em Goiânia e Trindade.")).toBeInTheDocument();
  expect(screen.getByText("No catálogo desde 20/12/2026.")).toBeInTheDocument();
  expect(screen.queryByText("Não informado")).not.toBeInTheDocument();
  expect(screen.queryByText("Suítes")).not.toBeInTheDocument();
  expect(screen.queryByRole("link", { name: /Falar com/ })).not.toBeInTheDocument();
});

it("what is refused and what is no id at all read the same", async () => {
  server.use(http.get("*/api/catalogue/offers/:id", notFound));
  const refused = open();
  expect(await screen.findByText("Este imóvel não está no catálogo.")).toBeInTheDocument();
  const said = refused.container.textContent;
  refused.unmount();
  read = [];
  const noId = open(undefined, "qualquer-coisa");
  expect(noId.container.textContent).toBe(said);
  expect(read).toEqual([]);
});

it("one that leaves the catalogue with the page open takes everything with it", async () => {
  const { client } = open();
  await addressTitle();
  server.use(http.get("*/api/catalogue/offers/:id", notFound));
  await act(() => client.invalidateQueries({ queryKey: offerKey(offerId) }));
  expect(await screen.findByText("Este imóvel não está no catálogo.")).toBeInTheDocument();
  expect(screen.queryByText(/Ana Exemplo|Setor Inventado/)).not.toBeInTheDocument();
});

it("asks with one reason, says what the captor will see, and leaves the focus on the new state", async () => {
  const sent: { action_id: string; reason: string }[] = [];
  server.use(
    http.post("*/api/catalogue/offers/:id/requests", async ({ request: asked }) => {
      sent.push((await asked.json()) as (typeof sent)[number]);
      return HttpResponse.json({ data: request() }, { status: 201 });
    }),
  );
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Pedir endereço" }));
  const sheet = within(await screen.findByRole("dialog", { name: "Pedir endereço" }));
  expect(await sheet.findByText(/o seu WhatsApp para parceiros, \(62\) 99999-0000, e o motivo\./)).toBeInTheDocument();
  await userEvent.click(sheet.getByRole("button", { name: "Enviar pedido" }));
  expect(await sheet.findByText("Escolha um motivo.")).toBeInTheDocument();
  expect(sent).toEqual([]);
  await userEvent.click(sheet.getByRole("radio", { name: "Quero marcar uma visita" }));
  await userEvent.click(sheet.getByRole("button", { name: "Enviar pedido" }));
  expect(await screen.findByText("Pedido enviado em 27/12/2026. Vale até 03/01/2099.")).toBeInTheDocument();
  expect(sent).toEqual([{ reason: "visit", action_id: expect.any(String) }]);
  const title = await addressTitle();
  await waitFor(() => expect(title).toHaveFocus());
  expect(screen.getByRole("button", { name: "Retirar pedido" })).toBeInTheDocument();
});

it("after a lost answer, sending again carries the same code", async () => {
  const codes: string[] = [];
  server.use(
    http.post("*/api/catalogue/offers/:id/requests", async ({ request: asked }) => {
      codes.push(((await asked.json()) as { action_id: string }).action_id);
      return codes.length === 1 ? HttpResponse.error() : HttpResponse.json({ data: request() }, { status: 201 });
    }),
  );
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Pedir endereço" }));
  await userEvent.click(await screen.findByRole("radio", { name: "Tenho um cliente interessado" }));
  await userEvent.click(screen.getByRole("button", { name: "Enviar pedido" }));
  expect(await screen.findByText(/toque de novo em Enviar pedido, sem mudar nada: ele não vai duas vezes\./i)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Enviar pedido" }));
  expect(await screen.findByText(/^Pedido enviado em/)).toBeInTheDocument();
  expect(codes).toHaveLength(2);
  expect(codes[1]).toBe(codes[0]);
});

it.each([
  [429, "daily_limit_reached", "Limite", "Você já fez 10 pedidos hoje. Tente amanhã."],
  [409, "refused", "Ana Exemplo ainda tem 5 pedidos seus para responder.", "Ana Exemplo ainda tem 5 pedidos seus para responder."],
])("a request refused with %i says why in the sheet", async (status, code, message, text) => {
  server.use(http.post("*/api/catalogue/offers/:id/requests", () => refuse(status, code, message)));
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Pedir endereço" }));
  await userEvent.click(await screen.findByRole("radio", { name: "Quero marcar uma visita" }));
  await userEvent.click(screen.getByRole("button", { name: "Enviar pedido" }));
  expect(await screen.findByText(text)).toBeInTheDocument();
});

it("withdraws without a question", async () => {
  serveOffer({ request: request() });
  server.use(
    http.post("*/api/catalogue/requests/:id/withdraw", () => HttpResponse.json({ data: request({ status: "withdrawn", version: 2 }) })),
  );
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Retirar pedido" }));
  expect(await screen.findByRole("button", { name: "Pedir endereço" })).toBeInTheDocument();
  expect(await addressTitle()).toHaveFocus();
});

it("the released address opens only when asked for, stays out of the memory, the title and the page address, and closes", async () => {
  serveOffer({ request: request(released) });
  let openings = 0;
  server.use(
    http.post("*/api/catalogue/requests/:id/address", () => {
      openings++;
      return HttpResponse.json({ data: home });
    }),
  );
  const { client } = open();
  expect(await screen.findByRole("link", { name: "Falar com Ana Exemplo (abre em nova aba)" })).toHaveAttribute(
    "href",
    "https://wa.me/5562999991111",
  );
  expect(openings).toBe(0);
  const around = () => [window.location.href, window.history.length, document.title, JSON.stringify(window.history.state)];
  const before = around();

  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"], shouldAdvanceTime: true });
  const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
  await user.click(screen.getByRole("button", { name: "Ver endereço" }));
  const address = (await screen.findByText("Rua Inventada, 123")).closest("address");
  await waitFor(() => expect(address).toHaveFocus());
  expect(address).toHaveTextContent("Unidade 804");
  expect(address).toHaveTextContent("CEP 74000-000");

  const kept = client.getQueryCache().getAll().map(({ state }) => state.data);
  expect(JSON.stringify([kept, { ...localStorage }, { ...sessionStorage }])).not.toContain("Rua Inventada");
  expect(around()).toEqual(before);

  act(() => void vi.advanceTimersByTime(5 * 60_000));
  expect(await screen.findByText("O endereço foi escondido. Abra de novo se precisar.")).toBeInTheDocument();
  expect(screen.queryByText("Rua Inventada, 123")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Ver endereço" })).toHaveFocus();
  act(() => void vi.advanceTimersByTime(1_000));
  const sent = client.getMutationCache().getAll().map(({ state }) => state.data);
  expect(JSON.stringify(sent)).not.toContain("Rua Inventada");
});

async function openAddress() {
  serveOffer({ request: request(released) });
  server.use(http.post("*/api/catalogue/requests/:id/address", () => HttpResponse.json({ data: home })));
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Ver endereço" }));
  await screen.findByText("Rua Inventada, 123");
}

it("the copy of the page that is left when the account changes in another tab does not have the address", async () => {
  await openAddress();
  const copied = freezePage().copies.map((copy) => copy.textContent).join();
  expect(copied).toContain("Endereço completo");
  expect(copied).not.toMatch(/Rua Inventada|74000-000/);
});

it("the address is hidden when its time passed with the page hidden, before any timer runs", async () => {
  await openAddress();
  vi.useFakeTimers({ toFake: ["Date"], now: Date.now() + 4 * 60_000 });
  fireEvent(document, new Event("visibilitychange"));
  expect(screen.getByText("Rua Inventada, 123")).toBeInTheDocument();
  vi.setSystemTime(Date.now() + 2 * 60_000);
  fireEvent(document, new Event("visibilitychange"));
  expect(screen.queryByText("Rua Inventada, 123")).not.toBeInTheDocument();
  expect(screen.getByText("O endereço foi escondido. Abra de novo se precisar.")).toBeInTheDocument();
});

it("a page that the browser keeps for Voltar is kept without the address, which opens again when asked for", async () => {
  await openAddress();
  fireEvent(window, new Event("pagehide"));
  expect(screen.queryByText("Rua Inventada, 123")).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Ver endereço" }));
  expect(await screen.findByText("Rua Inventada, 123")).toBeInTheDocument();
});

it("the button of a photo says which one it is, and what its caption says", async () => {
  open();
  expect(await screen.findByRole("button", { name: "Ampliar foto 1 de 2: Sala" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Ampliar foto 2 de 2" })).toBeInTheDocument();
});

it("an access that ended meanwhile shows the new state, and no address", async () => {
  serveOffer({ request: request(released) });
  open();
  const button = await screen.findByRole("button", { name: "Ver endereço" });
  server.use(http.post("*/api/catalogue/requests/:id/address", notFound));
  serveOffer({ request: request({ status: "ended", ended_at: "2027-01-10T15:00:00Z", released_until: "2099-01-26" }) });
  await userEvent.click(button);
  expect(await screen.findByText("Seu acesso ao endereço terminou em 10/01/2027.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Pedir de novo" })).toBeInTheDocument();
});

it("a reserved property takes no request", async () => {
  serveOffer({ is_reserved: true });
  open();
  expect(await screen.findByText("Imóvel reservado: não recebe pedidos agora.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Pedir/ })).not.toBeInTheDocument();
});

it("who only reads has no button", async () => {
  serveOffer({ request: request(released) });
  open(["property:read"]);
  expect(await screen.findByText("Só o titular ou um administrador da sua conta pede o endereço.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /endereço/i })).not.toBeInTheDocument();
});

it("the own property says how the others see it, and why it is out", async () => {
  serveOffer({ is_mine: true, holds: ["no_price", "no_photo"] });
  open();
  expect(await screen.findByText("É assim que outros corretores veem o seu imóvel.")).toBeInTheDocument();
  expect(screen.getByText("Fora do catálogo agora: sem preço de venda, sem foto.")).toBeInTheDocument();
  expect(screen.getByText("Outros corretores precisam pedir o endereço a você.")).toBeInTheDocument();
});

it("each photo opens larger, and gives the focus back", async () => {
  open();
  const second = await screen.findByRole("button", { name: "Ampliar foto 2 de 2" });
  await userEvent.click(second);
  const sheet = within(await screen.findByRole("dialog", { name: "Fotos" }));
  expect(sheet.getByText("Foto 2 de 2")).toBeInTheDocument();
  await userEvent.click(sheet.getByRole("button", { name: "Próxima" }));
  expect(sheet.getByText("Foto 1 de 2: Sala")).toBeInTheDocument();
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(second).toHaveFocus());
});
