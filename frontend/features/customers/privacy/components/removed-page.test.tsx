import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { freezePage } from "@/components/shared/freeze-page";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import type { RemovedContact } from "../api/use-privacy";
import { RemovedPage } from "./removed-page";

const { replaceDocument } = vi.hoisted(() => ({ replaceDocument: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn() }) }));
vi.mock("@/lib/session", async (original) => ({ ...(await original<object>()), replaceDocument }));

const owner = ["customer:read", "customer:write", "customer:document", "customer:manage"];
const bia: RemovedContact = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  name: "Bia Inventada",
  whatsapp_last_digits: "1234",
  // Already the next day in UTC.
  removed_at: "2026-12-24T01:00:00Z",
  takes_a_request: false,
  has_open_request: false,
};
const caio: RemovedContact = { ...bia, id: "0193e0a0-0000-7000-8000-0000000000c1", name: "Caio Exemplo", whatsapp_last_digits: null };

let people: RemovedContact[];
let asked: string[];
const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
const refuse = (status: number) =>
  HttpResponse.json({ error: { code: "error", field: null, message: "Erro" } }, { status });

const open = (searchParams = "", permissions = owner) =>
  renderSignedIn(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <RemovedPage />
    </NuqsTestingAdapter>,
    permissions,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));

afterEach(() => vi.unstubAllGlobals());

beforeEach(() => {
  people = [bia, caio];
  asked = [];
  onUrlUpdate.mockReset();
  replaceDocument.mockReset();
  Element.prototype.scrollIntoView = vi.fn();
  server.use(
    http.get("*/api/contacts/removed", ({ request }) => {
      asked.push(new URL(request.url).search);
      return HttpResponse.json({ data: people, meta: { page: 1, per_page: 20, total: people.length } });
    }),
    http.get("*/api/contacts/:id/anonymize", () => HttpResponse.json({ data: { rentals: [], erased_rental_files: [], leaving_units: [], deals_with_other_people: [], properties: [], kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [], arrived_from: [] } })),
    http.get("*/api/contacts/:id/erasure-items", () => HttpResponse.json({ data: { properties: [], erased_rental_files: [], leaving_units: [], kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [] } })),
    http.post("*/api/contacts/:id/anonymize", () => new HttpResponse(null, { status: 204 })),
    http.get("*/api/contacts/:id/restoration", () => HttpResponse.json({ data: { follow_ups: 0, late_follow_ups: 0, same_whatsapp: [] } })),
    http.post("*/api/contacts/:id/restoration", ({ params }) => {
      people = people.filter(({ id }) => id !== params.id);
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

it("tells the people apart, without a link to a record that no longer opens", async () => {
  open();
  const [, first, second] = await screen.findAllByRole("row");
  expect(first).toHaveTextContent("Bia InventadaWhatsApp com final 123423/12/2026");
  expect(second).toHaveTextContent("Caio ExemploNão informado23/12/2026");
  expect(screen.getByRole("button", { name: "Anonimizar Bia Inventada, WhatsApp final 1234" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Exportar dados de Caio Exemplo, removido em 23/12/2026" })).toBeInTheDocument();
  expect(within(screen.getByRole("table")).queryByRole("link")).not.toBeInTheDocument();
  expect(screen.queryByRole("link", { name: "Ver pedidos para apagar dados" })).not.toBeInTheDocument();
  expect(asked).toEqual(["?page=1&per_page=20"]);
});

it("never puts what is searched in the address, and goes back to the first page", async () => {
  open("?pagina=2");
  await screen.findByRole("table");
  people = [];
  await userEvent.type(screen.getByRole("searchbox"), "bia inventada");
  expect(await screen.findByText("Nenhum cliente removido com esta busca")).toBeInTheDocument();
  expect(asked.at(-1)).toBe("?text=bia%20inventada&page=1&per_page=20");
  for (const [{ queryString }] of onUrlUpdate.mock.calls) expect(queryString).not.toMatch(/bia/i);
  const [copied] = freezePage().copies.flatMap((copy) => [...copy.querySelectorAll<HTMLInputElement>("input[type=search]")]);
  expect(copied).toHaveValue("");
  expect(copied).not.toHaveAttribute("value");
  await press("Limpar busca");
  expect(screen.getByRole("searchbox")).toHaveFocus();
  expect(screen.getByRole("searchbox")).toHaveValue("");
});

it("says where else to look only after a search that found nobody", async () => {
  people = [];
  renderSignedIn(<NuqsTestingAdapter><RemovedPage><p>Procure em outro lugar</p></RemovedPage></NuqsTestingAdapter>, ["customer:read", "customer:manage"]);
  expect(await screen.findByText("Nenhum cliente removido")).toBeInTheDocument();
  expect(screen.queryByText("Procure em outro lugar")).not.toBeInTheDocument();
  await userEvent.type(screen.getByRole("searchbox"), "bia inventada");
  expect(await screen.findByText("Procure em outro lugar")).toBeInTheDocument();
});

it("does not send a CPF, and searches the whole WhatsApp", async () => {
  open();
  await screen.findByRole("table");
  await userEvent.type(screen.getByRole("searchbox"), "529.982.247-25");
  expect(await screen.findByText(/não dá para buscar por CPF, CNPJ ou só uma parte do telefone/)).toBeInTheDocument();
  // Longer than the wait of the field and the way to the API.
  await new Promise((resolve) => setTimeout(resolve, 300));
  expect(asked).toHaveLength(1);
  await userEvent.clear(screen.getByRole("searchbox"));
  await userEvent.type(screen.getByRole("searchbox"), "(62) 99999-1234");
  await waitFor(() => expect(new URLSearchParams(asked.at(-1)).get("text")).toBe("(62) 99999-1234"));
});

it("anonymizes and comes back to this list", async () => {
  open();
  await press("Anonimizar Bia Inventada, WhatsApp final 1234");
  await userEvent.type(await screen.findByLabelText("Digite Bia Inventada para confirmar"), "bia inventada");
  await press("Anonimizar");
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/clientes/removidos", "Dados apagados."));
});

it("asks, instead of erasing, for the customer that someone else brought", async () => {
  people = [bia, { ...caio, takes_a_request: true }];
  const sent = vi.fn(() => HttpResponse.error());
  const erased = vi.fn(() => new HttpResponse(null, { status: 204 }));
  server.use(
    http.get("*/api/contacts/:id/anonymize", () =>
      HttpResponse.json({ data: { contest_until: "2027-01-03", rentals: [], erased_rental_files: [], leaving_units: [], deals_with_other_people: [], properties: [], kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [], arrived_from: [] } }),
    ),
    http.get("*/api/erasure-requests", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.post("*/api/contacts/:id/erasure-requests", sent),
    http.post("*/api/contacts/:id/anonymize", erased),
  );
  open();
  expect(await screen.findByRole("button", { name: "Anonimizar Bia Inventada, WhatsApp final 1234" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Anonimizar Caio/ })).not.toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Ver pedidos para apagar dados" })).toHaveAttribute("href", "/clientes/apagamentos");
  const opener = "Pedir para apagar dados de Caio Exemplo, removido em 23/12/2026";
  await press(opener);
  const sheet = within(await screen.findByRole("dialog", { name: "Pedir para apagar dados" }));
  expect(await sheet.findByText(/pode contestar até o fim do dia 03\/01\/2027/)).toBeInTheDocument();
  expect(sheet.queryByText(/não pode ser unido nem removido/)).not.toBeInTheDocument();
  await userEvent.type(sheet.getByLabelText("Motivo"), "Pediu por e-mail");
  await userEvent.type(sheet.getByLabelText("Senha atual"), "senha inventada");
  await press("Enviar pedido");
  expect(await sheet.findByText(/Confira em Pedidos para apagar dados antes de tentar de novo/)).toBeInTheDocument();
  server.use(
    http.post("*/api/contacts/:id/erasure-requests", () => HttpResponse.json({ data: { id: "pedido" } }, { status: 201 })),
  );
  await userEvent.type(sheet.getByLabelText("Senha atual"), "senha inventada");
  const { held, release } = heldRequest();
  server.use(
    http.get("*/api/contacts/removed", async () => {
      await held;
      return HttpResponse.json({
        data: [bia, { ...caio, takes_a_request: true, has_open_request: true }],
        meta: { page: 1, per_page: 20, total: 2 },
      });
    }),
  );
  await press("Enviar pedido");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("button", { name: opener })).toHaveFocus());
  release();
  const row = await screen.findByRole("row", { name: /Caio Exemplo.*Pedido em aberto/ });
  expect(within(row).queryByRole("button", { name: /apagar/ })).not.toBeInTheDocument();
  await waitFor(() => expect(row).toHaveFocus());
  expect(sent).toHaveBeenCalledOnce();
  expect(erased).not.toHaveBeenCalled();
});

it("goes to the row when the list comes back before the sheet has closed", async () => {
  people = [{ ...caio, takes_a_request: true }];
  server.use(
    http.get("*/api/erasure-requests", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.post("*/api/contacts/:id/erasure-requests", () => {
      people = [{ ...caio, takes_a_request: true, has_open_request: true }];
      return HttpResponse.json({ data: { id: "pedido" } }, { status: 201 });
    }),
  );
  const { client } = open();
  await press(/^Pedir para apagar dados de Caio/);
  await userEvent.type(await screen.findByLabelText("Motivo"), "Pediu por e-mail");
  await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
  // Already read again by somebody else while the sheet is open.
  people = [{ ...caio, takes_a_request: true, has_open_request: true }];
  await client.invalidateQueries({ queryKey: ["customers", "removed"] });
  await screen.findByText("Pedido em aberto");
  await press("Enviar pedido");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("row", { name: /Caio Exemplo/ })).toHaveFocus());
});

it("starts a new request for each person", async () => {
  people = [bia, caio].map((person) => ({ ...person, takes_a_request: true }));
  server.use(
    http.post("*/api/contacts/:id/erasure-requests", () =>
      HttpResponse.json({ data: { closed_on: "2026-12-22", allowed_on: "2031-12-22" } }),
    ),
    http.get("*/api/erasure-requests", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
  );
  open();
  const [first, second] = await screen.findAllByRole("button", { name: /^Pedir para apagar/ });
  fireEvent.click(first);
  await userEvent.type(await screen.findByLabelText("Motivo"), "Pedido da Bia");
  await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
  await press("Enviar pedido");
  expect(await screen.findByText("Nada foi pedido")).toBeInTheDocument();
  // Before the first sheet has left the page.
  fireEvent.click(second);
  expect(await screen.findByLabelText("Motivo")).toHaveValue("");
  expect(screen.queryByText("Nada foi pedido")).not.toBeInTheDocument();
});

it.each([
  ["sent", () => HttpResponse.json({ data: { id: "pedido" } }, { status: 201 }), "Pedido enviado. Nada foi apagado ainda."],
  [
    "kept by a closed deal",
    () => HttpResponse.json({ data: { closed_on: "2026-12-22", allowed_on: "2031-12-22" } }),
    "Nada foi pedido: um negócio fechado guarda estes dados.",
  ],
  ["lost", () => HttpResponse.error(), /^Não deu para confirmar se o pedido foi enviado\. Confira em Pedidos para apagar dados/],
])("offers no record of a removed customer when the answer arrives on another page: %s", async (_, answer, says) => {
  onTestFinished(() => {
    toast.dismiss();
    window.history.replaceState(null, "", "/");
  });
  window.history.replaceState(null, "", "/clientes/removidos");
  people = [{ ...caio, takes_a_request: true }];
  const { held, release } = heldRequest();
  server.use(
    http.get("*/api/erasure-requests", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.post("*/api/contacts/:id/erasure-requests", async () => {
      await held;
      return answer();
    }),
  );
  const { unmount } = open();
  await press(/^Pedir para apagar dados de Caio/);
  await userEvent.type(await screen.findByLabelText("Motivo"), "Pediu por e-mail");
  await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
  await press("Enviar pedido");
  unmount();
  window.history.replaceState(null, "", "/clientes/outro");
  render(<Toaster />);
  release();
  expect(await screen.findByText(says)).toBeInTheDocument();
  expect(screen.getByText(/É de um cliente removido que você abriu antes\.$/)).toBeInTheDocument();
  expect(screen.queryByText("Abrir ficha")).not.toBeInTheDocument();
  expect(screen.queryByText(/Caio/)).not.toBeInTheDocument();
});

it("says that the person was already erased when asking finds nobody", async () => {
  people = [{ ...bia, takes_a_request: true }];
  server.use(
    http.get("*/api/contacts/:id/anonymize", () => refuse(404)),
    http.get("*/api/erasure-requests", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
  );
  open();
  await press(/^Pedir para apagar dados de Bia/);
  expect(await screen.findByRole("heading", { name: "Não encontramos este cliente" })).toHaveFocus();
  expect(screen.getByText("Os dados dele podem já ter sido apagados.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Tentar novamente" })).not.toBeInTheDocument();
  people = [];
  await press("Entendi");
  expect(await screen.findByText("Nenhum cliente removido")).toBeInTheDocument();
});

it("reads the list again after finding out that the person was already erased", async () => {
  server.use(http.get("*/api/contacts/:id/anonymize", () => refuse(404)));
  open();
  await press("Anonimizar Bia Inventada, WhatsApp final 1234");
  expect(await screen.findByText("Os dados dele podem já ter sido apagados.")).toBeInTheDocument();
  people = [caio];
  await press("Entendi");
  await waitFor(() => expect(screen.queryByText("Bia Inventada")).not.toBeInTheDocument());
});

it("reads the list again also when the export finds nobody", async () => {
  server.use(http.post("*/api/contacts/:id/exports", () => refuse(404)));
  open();
  await press("Exportar dados de Bia Inventada, WhatsApp final 1234");
  await press("Baixar arquivo");
  expect(await screen.findByText(/^Não encontramos este cliente/)).toBeInTheDocument();
  people = [caio];
  await press("Cancelar");
  await waitFor(() => expect(screen.queryByText("Bia Inventada")).not.toBeInTheDocument());
});

it("does not say that nobody was removed before the answer comes", async () => {
  open("?pagina=2");
  await screen.findByRole("table");
  people = [];
  await userEvent.type(screen.getByRole("searchbox"), "ninguém");
  await screen.findByText("Nenhum cliente removido com esta busca");
  people = [bia];
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  server.use(
    http.get("*/api/contacts/removed", async () => {
      await held;
      return HttpResponse.json({ data: people, meta: { page: 1, per_page: 20, total: 1 } });
    }),
  );
  await press("Limpar busca");
  await waitFor(() => expect(screen.queryByText("Nenhum cliente removido com esta busca")).not.toBeInTheDocument());
  expect(screen.queryByText("Nenhum cliente removido")).not.toBeInTheDocument();
  release();
  expect(await screen.findByText("Bia Inventada")).toBeInTheDocument();
});

it("exports from inside the other sheet, without the files, and returns to the row", async () => {
  open();
  await press("Anonimizar Bia Inventada, WhatsApp final 1234");
  await press("Exportar dados");
  const sheet = await screen.findByRole("dialog", { name: "Exportar dados de Bia Inventada" });
  expect(within(sheet).queryByText("Arquivos desta pessoa")).not.toBeInTheDocument();
  await waitFor(() => expect(screen.getAllByRole("dialog")).toHaveLength(1));
  await press("Cancelar");
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Anonimizar Bia Inventada, WhatsApp final 1234" })).toHaveFocus(),
  );
});

it("says that nobody was removed, that the page does not exist and that it failed", async () => {
  people = [];
  const { unmount } = open();
  expect(await screen.findByText("Nenhum cliente removido")).toBeInTheDocument();
  unmount();
  server.use(
    http.get("*/api/contacts/removed", () => HttpResponse.json({ data: [], meta: { page: 9, per_page: 20, total: 2 } })),
  );
  const past = open("?pagina=9");
  expect(await screen.findByText("Esta página não existe")).toBeInTheDocument();
  past.unmount();
  server.use(http.get("*/api/contacts/removed", () => refuse(422)));
  open();
  expect(await screen.findByText("Não foi possível carregar os clientes removidos.")).toBeInTheDocument();
});

it("asks nothing for who cannot erase", async () => {
  open("", ["customer:read", "customer:write", "customer:document"]);
  expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
  expect(screen.queryByRole("searchbox")).not.toBeInTheDocument();
  expect(asked).toEqual([]);
});

it.each([
  [403, "forbidden", "Acesso não permitido"],
  [404, "not_found", "Não encontramos este cliente"],
])("takes the request away when its preview is refused with the page in sight, %i", async (status, code, title) => {
  people = [{ ...caio, takes_a_request: true }];
  server.use(http.get("*/api/erasure-requests", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })));
  open();
  await press(/^Pedir para apagar dados de Caio/);
  await userEvent.type(await screen.findByLabelText("Motivo"), "Pediu por e-mail");
  server.use(
    http.get("*/api/contacts/:id/anonymize", () => HttpResponse.json({ error: { code, field: null, message: "x" } }, { status })),
  );
  act(() => void window.dispatchEvent(new Event("visibilitychange")));
  expect(await screen.findByRole("heading", { name: title })).toHaveFocus();
  expect(screen.queryByLabelText("Motivo")).not.toBeInTheDocument();
});

const restoreBia = "Restaurar Bia Inventada, WhatsApp final 1234";
const restoration = (data: object) => http.get("*/api/contacts/:id/restoration", () => HttpResponse.json({ data }));

it("asks before restoring, and goes to the next row", async () => {
  onTestFinished(() => void toast.dismiss());
  render(<Toaster />);
  open();
  await press(restoreBia);
  const sheet = within(await screen.findByRole("dialog", { name: "Restaurar Bia Inventada?" }));
  expect(await sheet.findByText("Só faça isto se a pessoa não pediu para sair.")).toBeInTheDocument();
  expect(sheet.queryByText(/Agenda|WhatsApp|quem trouxe/)).not.toBeInTheDocument();
  await press("Cancelar");
  await waitFor(() => expect(screen.getByRole("button", { name: restoreBia })).toHaveFocus());
  expect(people).toHaveLength(2);
  await press(restoreBia);
  await press("Restaurar");
  expect(await screen.findByText("Cliente restaurado.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Abrir ficha" })).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByText("Bia Inventada")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("row", { name: /Caio Exemplo/ })).toHaveFocus());
});

it("goes to the title, and to the page before, after the only one of the page", async () => {
  people = [bia];
  open("?pagina=2");
  await press(restoreBia);
  await press("Restaurar");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("");
});

it.each([
  [1, 0, "1 follow-up aberto volta para a Agenda."],
  [1, 1, "1 follow-up aberto volta para a Agenda, já atrasado."],
  [3, 0, "3 follow-ups abertos voltam para a Agenda."],
  [3, 1, "3 follow-ups abertos voltam para a Agenda, 1 já atrasado."],
  [3, 2, "3 follow-ups abertos voltam para a Agenda, 2 já atrasados."],
  [3, 3, "3 follow-ups abertos voltam para a Agenda, todos já atrasados."],
])("says how many follow-ups come back, %i with %i late", async (follow_ups, late_follow_ups, text) => {
  server.use(restoration({ follow_ups, late_follow_ups, same_whatsapp: [] }));
  open();
  await press(restoreBia);
  expect(await screen.findByText(text)).toBeInTheDocument();
});

it("shows who has the same WhatsApp, and that the broker is told", async () => {
  people = [{ ...bia, takes_a_request: true }, { ...caio, takes_a_request: true, has_open_request: true }];
  server.use(restoration({ follow_ups: 0, late_follow_ups: 0, same_whatsapp: [{ id: "outra", name: "Bia Repetida" }] }));
  open();
  await press(restoreBia);
  expect(await screen.findByText(/Já existe outro cadastro com o mesmo WhatsApp\. Restaurar mesmo assim\?/)).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Bia Repetida" })).toHaveAttribute("href", "/clientes/outra");
  expect(screen.getByText("Ele volta para quem trouxe o cliente, que recebe um aviso.")).toBeInTheDocument();
  await press("Cancelar");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(screen.queryByRole("button", { name: /^Restaurar Caio/ })).not.toBeInTheDocument();
});

const refusal = "Outro cadastro já tem o CPF ou CNPJ deste cliente.";
const askedToErase =
  "Houve um pedido para apagar todos os dados deste cliente, encerrado sem o documento da pessoa. Não dá para restaurar.";
it.each([
  ["refused", () => HttpResponse.json({ error: { code: "refused", field: null, message: refusal } }, { status: 409 }), refusal],
  [
    "asked to erase before",
    () => HttpResponse.json({ error: { code: "refused", field: null, message: askedToErase } }, { status: 409 }),
    askedToErase,
  ],
  [
    "changed meanwhile",
    () => HttpResponse.json({ error: { code: "conflict", field: null, message: "x" } }, { status: 409 }),
    "O cadastro mudou agora, e nada foi restaurado. Toque de novo em Restaurar.",
  ],
  [
    "lost",
    () => HttpResponse.error(),
    "Não deu para confirmar se o cliente foi restaurado. Confira em Clientes antes de tentar de novo.",
  ],
])("says in the sheet why it was not restored: %s", async (_, answer, text) => {
  server.use(http.post("*/api/contacts/:id/restoration", answer));
  open();
  await press(restoreBia);
  await press("Restaurar");
  const said = await screen.findByText(text);
  expect(said.closest("[tabindex='-1']")).toHaveFocus();
  expect(screen.getByRole("button", { name: "Restaurar" })).toBeInTheDocument();
});

it.each(["GET", "POST"] as const)("says that it is not there any more when the %s finds nobody", async (method) => {
  server.use(http[method === "GET" ? "get" : "post"]("*/api/contacts/:id/restoration", () => refuse(404)));
  open();
  await press(restoreBia);
  if (method === "POST") await press("Restaurar");
  expect(await screen.findByRole("heading", { name: "Não encontramos este cliente" })).toHaveFocus();
  people = [caio];
  await press("Entendi");
  await waitFor(() => expect(screen.queryByText("Bia Inventada")).not.toBeInTheDocument());
});

it("says it without the name when the answer arrives after the sheet was closed", async () => {
  onTestFinished(() => void toast.dismiss());
  const { held, release } = heldRequest();
  server.use(
    http.post("*/api/contacts/:id/restoration", async () => {
      await held;
      return HttpResponse.json({ error: { code: "refused", field: null, message: refusal } }, { status: 409 });
    }),
  );
  render(<Toaster />);
  open();
  await press(restoreBia);
  await press("Restaurar");
  expect(await screen.findByRole("button", { name: "Restaurando…" })).toBeInTheDocument();
  await press("Cancelar");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  release();
  expect(await screen.findByText(refusal)).toBeInTheDocument();
  expect(screen.getByText("O envio de “Restaurar cliente” falhou depois que você fechou.")).toBeInTheDocument();
});
