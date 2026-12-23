import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import { ContactPage } from "./contact-page";
import { ContactsPage } from "./contacts-page";
import { RequestsPage } from "./requests-page";
import { bia, list, refuse, serveRecord } from "./test-support";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), push: vi.fn() }), usePathname: () => "/clientes" }));

type Schemas = components["schemas"];
type Origin = Schemas["ContactOriginDto"];
type Row = Schemas["OwnershipRequestDto"];

const broker = ["customer:read", "customer:write", "customer:document"];
const manager = [...broker, "customer:manage"];
const ofCaio: Origin = { ownership: "broker", owner_id: "caio", assignee_id: "caio", changed_by_others: [] };
const ofAgency: Origin = { ownership: "agency", owner_id: null, assignee_id: "caio", changed_by_others: [] };
const open = { id: "pedido", to: "agency", can_answer: false, can_cancel: false } as const;
let origin: Origin;
let sent: unknown[];

const team = (reader: string) =>
  serveMembers([
    { ...member("ana", "Ana Exemplo", reader === "ana"), role: "owner" },
    member("caio", "Caio Teste", reader === "caio"),
    member("davi", "Davi Teste", reader === "davi"),
    { ...member("eva", "Eva Teste", reader === "eva"), role: "admin" },
  ]);
const openRecord = (permissions = manager) =>
  renderSignedIn(
    <>
      <ContactPage id={bia.id} />
      <Toaster />
    </>,
    permissions,
    "agency",
  );
const attendance = async () => within(await screen.findByRole("region", { name: "Atendimento" }));
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
const confirm = async (name: string) =>
  userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name }));
const ask = "Pedir mudança de quem trouxe";
const askSheet = async () => {
  await press(ask);
  const sheet = within(await screen.findByRole("dialog", { name: "Mudar quem trouxe" }));
  await sheet.findByRole("button", { name: "Enviar pedido" });
  return sheet;
};

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  origin = ofCaio;
  sent = [];
  serveRecord(() => ({ ...bia, origin }));
  team("ana");
  server.use(
    http.post("*/api/contacts/:id/ownership-requests", async ({ request }) => {
      sent.push(await request.json());
      origin = { ...origin, open_request: { ...open, can_cancel: true } };
      return HttpResponse.json({ data: { id: "pedido" } }, { status: 201 });
    }),
    http.post("*/api/ownership-requests/:id/:action", ({ params }) => {
      sent.push(params.action);
      origin = { ...origin, open_request: null };
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

describe("asking", () => {
  it("says what changes, sends the reason and lands on the notice", async () => {
    origin = { ...ofCaio, assignee_id: "davi" };
    openRecord();
    const sheet = await askSheet();
    expect(sheet.getByText(`Pedido: passar ${bia.name} para a imobiliária.`)).toBeInTheDocument();
    expect(sheet.getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
      "Caio Teste deixa de ver este cliente na hora, porque não é responsável por ele. Continua vendo os negócios de que cuida, mas perde os follow-ups sem negócio.",
      "Caio Teste não pode mais voltar aos valores que tinha preenchido.",
      "Se Caio Teste sair da imobiliária, o cliente fica nela.",
    ]);
    await userEvent.type(sheet.getByRole("textbox"), "Combinado na reunião");
    await userEvent.click(sheet.getByRole("button", { name: "Enviar pedido" }));
    expect(await screen.findByText("Pedido enviado.")).toBeInTheDocument();
    expect(sent).toEqual([{ reason: "Combinado na reunião" }]);
    const heading = await screen.findByRole("heading", { name: "Pedido para passar o cliente para a imobiliária" });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.queryByRole("button", { name: ask })).not.toBeInTheDocument();
    expect((await attendance()).getByText(/^Esperando a resposta de/)).toHaveTextContent(
      "Esperando a resposta de Caio Teste. Nada muda até lá.",
    );
  });

  it.each([
    ["is in charge", { ...ofCaio }, "Você continua como responsável e continua vendo o cadastro."],
    [
      "is not in charge",
      { ...ofCaio, assignee_id: "davi" },
      "Você deixa de ver este cliente na hora. Outra pessoa é a responsável por ele. Você continua vendo os negócios de que cuida, mas perde os follow-ups sem negócio.",
    ],
    [
      "and nobody is in charge",
      { ...ofCaio, assignee_id: null },
      "Você deixa de ver este cliente na hora. Ninguém é responsável por ele. Você continua vendo os negócios de que cuida, mas perde os follow-ups sem negócio.",
    ],
    [
      "receives it",
      ofAgency,
      "Você passa a ser quem trouxe este cliente. Se sair da imobiliária, ele vai com você, pela regra que você aceitou.",
    ],
  ] as [string, Origin, string][])("speaks to the broker who %s, and sends without a reason", async (_, of, first) => {
    origin = of;
    team("caio");
    openRecord(broker);
    const sheet = await askSheet();
    expect(sheet.getAllByRole("listitem")[0]).toHaveTextContent(first);
    await userEvent.click(sheet.getByRole("button", { name: "Enviar pedido" }));
    await waitFor(() => expect(sent).toEqual([{ reason: null }]));
    expect((await attendance()).getByText(/outro administrador ou do titular\. Nada muda até lá\./)).toBeInTheDocument();
  });

  it("does not say that an admin who brought the customer loses it", async () => {
    origin = { ...ofCaio, owner_id: "eva" };
    openRecord();
    const sheet = await askSheet();
    expect(sheet.queryByText(/deixa de ver/)).not.toBeInTheDocument();
    expect(sheet.queryByText(/continua como responsável/)).not.toBeInTheDocument();
  });

  it("offers nothing to a colleague in charge, and asks for one before passing a customer of the agency", async () => {
    origin = { ...ofCaio, assignee_id: "davi" };
    team("davi");
    const { unmount } = openRecord(broker);
    expect(await (await attendance()).findByText("Davi Teste (você)")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: ask })).not.toBeInTheDocument();
    unmount();
    origin = { ...ofAgency, assignee_id: null };
    team("ana");
    openRecord();
    expect(
      await screen.findByText("Para passar o cliente a alguém da equipe, escolha antes o responsável."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: ask })).not.toBeInTheDocument();
  });

  it("keeps the reason after each refusal", async () => {
    const answers = [
      () => refuse(422, "Texto longo demais.", "reason"),
      () => refuse(409, "Já existe um pedido aberto para este cliente.", null, "refused"),
      () => refuse(409, "Outra versão", null, "conflict"),
    ];
    server.use(http.post("*/api/contacts/:id/ownership-requests", () => answers.shift()?.()));
    openRecord();
    const sheet = await askSheet();
    await userEvent.type(sheet.getByRole("textbox"), "Combinado");
    const send = () => userEvent.click(sheet.getByRole("button", { name: "Enviar pedido" }));
    await send();
    expect(await sheet.findByText("Texto longo demais.")).toBeInTheDocument();
    await send();
    expect(await sheet.findByText("Já existe um pedido aberto para este cliente.")).toBeInTheDocument();
    await send();
    expect(await sheet.findByText("O cliente mudou. Confira e tente de novo.")).toBeInTheDocument();
    expect(sheet.getByRole("textbox")).toHaveValue("Combinado");
  });

  it("checks the length before sending", async () => {
    openRecord();
    const sheet = await askSheet();
    await userEvent.click(sheet.getByRole("textbox"));
    await userEvent.paste("a".repeat(501));
    await userEvent.click(sheet.getByRole("button", { name: "Enviar pedido" }));
    expect(await sheet.findByText("Use no máximo 500 caracteres.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });
});

describe("the open request", () => {
  it.each([
    ["Recusar", "Recusar pedido", "refuse", "Pedido recusado.", { can_answer: true }],
    ["Cancelar pedido", "Cancelar pedido", "cancel", "Pedido cancelado.", { can_cancel: true }],
  ])("%s asks first, ends the request and returns the focus", async (button, sure, action, said, can) => {
    origin = { ...ofCaio, open_request: { ...open, ...can } };
    openRecord();
    await press(button);
    expect(sent).toEqual([]);
    await confirm(sure);
    expect(await screen.findByText(said)).toBeInTheDocument();
    expect(sent).toEqual([action]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Atendimento" })).toHaveFocus());
    expect(screen.queryByRole("heading", { name: /^Pedido para passar/ })).not.toBeInTheDocument();
    expect(await screen.findByRole("button", { name: ask })).toBeInTheDocument();
  });

  it("sends once, and says why it was refused when the request is over", async () => {
    origin = { ...ofCaio, open_request: { ...open, can_answer: true } };
    const held = heldRequest();
    server.use(
      http.post("*/api/ownership-requests/:id/refuse", async () => {
        sent.push("refuse");
        await held.held;
        origin = { ...origin, open_request: null };
        return refuse(409, "Este pedido não vale mais.", null, "refused");
      }),
    );
    openRecord();
    await press("Recusar");
    await confirm("Recusar pedido");
    const busy = await screen.findByRole("button", { name: "Recusando…" });
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await userEvent.click(busy);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    held.release();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/^Este pedido não vale mais\.$/);
    expect(alert.parentElement).toHaveFocus();
    expect(sent).toEqual(["refuse"]);
    expect(screen.queryByRole("heading", { name: /^Pedido para passar/ })).not.toBeInTheDocument();
  });

  it("only waits for who watches, and says that changing who is in charge ends it", async () => {
    origin = { ...ofAgency, open_request: { ...open, to: "broker" } };
    openRecord();
    expect(
      await screen.findByRole("heading", { name: "Pedido para passar o cliente para Caio Teste" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Recusar|Cancelar pedido/ })).not.toBeInTheDocument();
    await press("Trocar responsável");
    const sheet = within(await screen.findByRole("dialog"));
    await userEvent.click(await sheet.findByRole("radio", { name: "Davi Teste" }));
    expect(sheet.getByRole("status")).toHaveTextContent("O pedido para passar o cliente para Caio Teste é cancelado.");
  });
});

describe("list of requests", () => {
  const row = (id: string, over: Partial<Row> = {}): Row => ({
    id,
    contact_id: bia.id,
    contact_name: "Bia Inventada",
    to: "agency",
    broker_id: "caio",
    requested_by_id: "caio",
    reason: null,
    status: "open",
    created_at: "2026-12-23T15:00:00Z",
    can_answer: false,
    can_cancel: false,
    ...over,
  });
  const answered = { answered_at: "2026-12-24T15:00:00Z" };
  const openList = (searchParams = "", kind: "agency" | "individual" = "agency") =>
    renderSignedIn(
      <NuqsTestingAdapter searchParams={searchParams} hasMemory>
        <RequestsPage />
      </NuqsTestingAdapter>,
      broker,
      kind,
    );

  it("tells what waits for whom and how each one ended", async () => {
    server.use(
      http.get("*/api/ownership-requests", () =>
        list([
          row("1", { can_answer: true, reason: "<b>Combinado</b>" }),
          row("2"),
          row("3", { to: "broker", requested_by_id: "ana" }),
          row("4", { status: "accepted", answered_by_id: "ana", ...answered }),
          row("5", { status: "cancelled", ...answered }),
          row("6", { contact_name: null, status: "refused", answered_by_id: "caio", ...answered }),
        ]),
      ),
    );
    openList("?situacao=todos");
    const items = (await screen.findAllByRole("row")).slice(1).map((item) => within(item));
    await items[0].findAllByText(/Caio Teste/);
    expect(items[0].getByText("Esperando a sua resposta")).toBeInTheDocument();
    expect(items[0].getByText("Motivo: <b>Combinado</b>")).toBeInTheDocument();
    for (const name of ["Bia Inventada", "Responder ao pedido de Bia Inventada"]) {
      expect(items[0].getByRole("link", { name })).toHaveAttribute("href", `/clientes/${bia.id}#atendimento`);
    }
    const texts = screen.getAllByRole("row").slice(1).map(({ textContent }) => textContent);
    expect(texts[1]).toContain("De Caio Teste para a imobiliáriaCaio Teste pediu em 23/12/2026");
    expect(texts[1]).toContain("Esperando outro administrador ou o titular");
    expect(texts[2]).toContain("Da imobiliária para Caio Teste");
    expect(texts[2]).toContain("Esperando Caio Teste");
    expect(texts[3]).toContain("Aceito por Ana Exemplo (você) em 24/12/2026");
    expect(texts[4]).toContain("Cancelado pelo sistema em 24/12/2026");
    expect(texts[5]).toContain("Cliente que você não atende mais");
    expect(items[5].queryByRole("link")).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("6 pedidos");
  });

  it("starts with the open ones, and shows all from the empty list", async () => {
    const asked: (string | null)[] = [];
    server.use(
      http.get("*/api/ownership-requests", ({ request }) => {
        asked.push(new URL(request.url).searchParams.get("status"));
        return list([]);
      }),
    );
    openList();
    expect(await screen.findByText("Nenhum pedido em aberto")).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Situação" }), "Recusados");
    expect(await screen.findByText("Nenhum pedido nesta situação")).toBeInTheDocument();
    expect(screen.getByRole("combobox")).toHaveFocus();
    await press("Ver todos os pedidos");
    expect(await screen.findByText("Nenhum pedido ainda")).toBeInTheDocument();
    expect(asked).toEqual(["open", "refused", null]);
  });

  it("asks nothing in an individual account, and its customers have no way in", async () => {
    const read = vi.fn(() => list([]));
    server.use(http.get("*/api/ownership-requests", read), http.get("*/api/contacts", () => list([])));
    const { unmount } = openList("", "individual");
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
    unmount();
    const customers = (kind: "agency" | "individual") =>
      renderSignedIn(<NuqsTestingAdapter><ContactsPage /></NuqsTestingAdapter>, broker, kind);
    const first = customers("individual");
    await screen.findByText("Nenhum cliente ainda");
    expect(screen.queryByRole("link", { name: /^Pedidos/ })).not.toBeInTheDocument();
    first.unmount();
    customers("agency");
    expect(await screen.findByRole("link", { name: "Pedidos sobre quem trouxe" })).toHaveAttribute(
      "href",
      "/clientes/pedidos",
    );
    expect(read).not.toHaveBeenCalled();
  });
});
