import { onlineManager, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { useState } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { heldRequest } from "@/test/late-failure";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import { ContactPage } from "./contact-page";
import { ContactsPage } from "./contacts-page";
import { RequestsPage } from "./requests-page";
import { bia, list, refuse, serveRecord } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

const { push, replaceDocument } = vi.hoisted(() => ({ push: vi.fn(), replaceDocument: vi.fn() }));
vi.mock("@/lib/session", async (original) => ({ ...(await original<object>()), replaceDocument }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), push }), usePathname: () => "/clientes" }));

type Schemas = components["schemas"];
type Origin = Schemas["ContactOriginDto"];
type Row = Schemas["OwnershipRequestDto"];

const broker = ["customer:read", "customer:write", "customer:document"];
const manager = [...broker, "customer:manage"];
const ofCaio: Origin = { ownership: "broker", owner_id: "caio", assignee_id: "caio", changed_by_others: [] };
const ofAgency: Origin = { ownership: "agency", owner_id: null, assignee_id: "caio", changed_by_others: [] };
const open = {
  id: "pedido",
  to: "agency",
  can_answer: false,
  can_cancel: false,
  requested_by_id: "ana",
  reason: null,
  created_at: "2026-12-23T15:00:00Z",
} as const;
let hold: Schemas["ContactDto"]["hold"];
let origin: Origin;
let version: number;
let sent: unknown[];

let reader: string;
const team = (current: string) => {
  reader = current;
  serveMembers([
    { ...member("ana", "Ana Exemplo", reader === "ana"), role: "owner" },
    member("caio", "Caio Teste", reader === "caio"),
    member("davi", "Davi Teste", reader === "davi"),
    { ...member("eva", "Eva Teste", reader === "eva"), role: "admin" },
  ]);
};
const openRecord = (permissions = manager) =>
  (openRowsWhenShown(), renderSignedIn(
    <>
      <ContactPage id={bia.id} />
      <Toaster />
    </>,
    permissions,
    "agency",
  ));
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
  push.mockClear();
  replaceDocument.mockClear();
  toast.dismiss();
});

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  hold = undefined;
  origin = ofCaio;
  version = 3;
  sent = [];
  serveRecord(() => ({ ...bia, version, origin, hold }));
  team("ana");
  server.use(
    http.get("*/api/owner-notices", () => list([])),
    http.post("*/api/contacts/:id/ownership-requests", async ({ request }) => {
      sent.push(await request.json());
      origin = { ...origin, open_request: { ...open, can_cancel: true, requested_by_id: reader } };
      return HttpResponse.json({ data: { id: "pedido" } }, { status: 201 });
    }),
    http.post("*/api/ownership-requests/:id/:action", async ({ params, request }) => {
      sent.push(params.action === "accept" ? await request.json() : params.action);
      origin = { ...origin, open_request: null };
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

describe("a customer held because their broker left", () => {
  const until = "2027-01-10";

  it.each([
    ["Caio Teste", "Caio Teste, que trouxe este cliente, saiu da imobiliária."],
    [null, "O corretor que trouxe este cliente saiu da imobiliária."],
  ])("says until when and what it is for, with the name %s, and offers no change", async (broker_name, left) => {
    hold = { until, broker_name };
    openRecord();
    expect(await screen.findByText(/saiu da imobiliária/)).toHaveTextContent(
      `Retido até o fim do dia 10/01/2027. ${left} Se o negócio não fechar até lá, o cliente é entregue ao corretor. Use os dados do cliente só para este negócio.`,
    );
    await attendance();
    expect(screen.queryByRole("button", { name: ask })).not.toBeInTheDocument();
  });

  it("shows why the API refuses to remove the customer", async () => {
    const why = "Este cliente está retido até 10/01/2027.";
    hold = { until, broker_name: "Caio Teste" };
    server.use(http.delete("*/api/contacts/:id", () => refuse(409, why, null, "refused")));
    openRecord();
    await press("Remover cliente");
    await confirm("Remover");
    expect(await screen.findByText(why)).toBeInTheDocument();
  });

  it("says nothing without a hold", async () => {
    openRecord();
    expect(await screen.findByRole("button", { name: ask })).toBeInTheDocument();
    expect(screen.queryByText(/Retido/)).not.toBeInTheDocument();
  });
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

  it.each([
    ["Recusar", "Recusar pedido", "recusado", () => refuse(500), true],
    ["Recusar", "Recusar pedido", "recusado", () => HttpResponse.error(), false],
    ["Cancelar pedido", "Cancelar pedido", "cancelado", () => HttpResponse.error(), true],
  ])("after a lost answer to %s, reads again and says where to check", async (button, sure, done, reply, wasSaved) => {
    origin = { ...ofCaio, open_request: { ...open, can_answer: button === "Recusar", can_cancel: button !== "Recusar" } };
    server.use(
      http.post("*/api/ownership-requests/:id/:action", () => {
        if (wasSaved) origin = { ...origin, open_request: null };
        return reply();
      }),
    );
    openRecord();
    await press(button);
    await confirm(sure);
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      `Não deu para confirmar se o pedido foi ${done}. Confira na ficha do cliente antes de repetir.`,
    );
    expect(screen.queryAllByRole("heading", { name: /^Pedido para passar/ })).toHaveLength(wasSaved ? 0 : 1);
    if (wasSaved) await waitFor(() => expect(alert.parentElement).toHaveFocus());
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

describe("accepting", () => {
  const toAnswer = { ...open, can_answer: true, reason: "Linha 1\nLinha 2" };
  const dialog = async (sure = true) => {
    await press("Aceitar");
    const box = within(await screen.findByRole("alertdialog"));
    if (sure) await waitFor(() => expect(box.getByRole("button", { name: "Aceitar pedido" })).toHaveAttribute("aria-disabled", "false"));
    return box;
  };

  it("shows who asked, when and why, and sends the version that was shown", async () => {
    origin = { ...ofAgency, open_request: { ...toAnswer, to: "broker", requested_by_id: "caio" } };
    openRecord();
    const place = await attendance();
    expect(await place.findByText(/pediu em 23\/12\/2026/)).toHaveTextContent("Caio Teste pediu em 23/12/2026.");
    expect(place.getByText(/^Motivo:/).textContent).toBe("Motivo: Linha 1\nLinha 2");
    const box = await dialog();
    expect(box.getByRole("heading")).toHaveTextContent("Passar o cliente para Caio Teste?");
    expect(box.getByRole("button", { name: "Cancelar" })).toHaveFocus();
    expect(box.getByText("Só Caio Teste vai poder remover o cliente e os negócios dele.")).toBeInTheDocument();
    await userEvent.click(box.getByRole("button", { name: "Aceitar pedido" }));
    expect(await screen.findByText("Pedido aceito.")).toBeInTheDocument();
    expect(sent).toEqual([{ version: 3 }]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Atendimento" })).toHaveFocus());
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it.each([
    ["someone else is in charge", "davi", true],
    ["nobody is in charge", null, true],
    ["in charge", "caio", false],
  ])("the broker who gives it with %s leaves the record: %s %s", async (_, assignee_id, leaves) => {
    team("caio");
    origin = { ...ofCaio, assignee_id, open_request: toAnswer };
    openRecord(broker);
    const box = await dialog();
    expect(Boolean(box.queryByText("Você deixa de ver este cliente na hora."))).toBe(leaves);
    await userEvent.click(box.getByRole("button", { name: "Aceitar pedido" }));
    if (leaves) {
      await waitFor(() =>
        expect(replaceDocument).toHaveBeenCalledWith("/clientes", {
          warning: "Pedido aceito. O cliente agora é da imobiliária, e você não vê mais o cadastro.",
        }),
      );
    } else expect(await screen.findByText("Pedido aceito.")).toBeInTheDocument();
    expect(replaceDocument).toHaveBeenCalledTimes(leaves ? 1 : 0);
  });

  it("reads the record on opening, so that the text is about who is in charge now", async () => {
    team("caio");
    origin = { ...ofCaio, open_request: toAnswer };
    openRecord(broker);
    await screen.findByRole("button", { name: "Aceitar" });
    origin = { ...origin, assignee_id: "davi" };
    version = 4;
    const box = await dialog();
    expect(box.getByText("Você deixa de ver este cliente na hora.")).toBeInTheDocument();
    await userEvent.click(box.getByRole("button", { name: "Aceitar pedido" }));
    await waitFor(() => expect(sent).toEqual([{ version: 4 }]));
  });

  it("accepts once while the question leaves, and not after Cancelar", async () => {
    origin = { ...ofAgency, open_request: { ...toAnswer, to: "broker", requested_by_id: "caio" } };
    const { gone } = holdLeavingSheets();
    openRecord();
    const cancelled = (await dialog()).getByRole("button", { name: "Aceitar pedido" });
    await press("Cancelar");
    await userEvent.click(cancelled);
    await gone(screen.getByRole("alertdialog"));
    const accept = (await dialog()).getByRole("button", { name: "Aceitar pedido" });
    expect(sent).toEqual([]);
    // With no wait between them: the answer takes the question away.
    fireEvent.click(accept);
    expect(screen.getByRole("alertdialog")).toHaveAttribute("data-state", "closed");
    fireEvent.click(accept);
    expect(await screen.findByText("Pedido aceito.")).toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("does not accept while the record is being read", async () => {
    origin = { ...ofCaio, open_request: { ...toAnswer, requested_by_id: "caio" } };
    openRecord();
    await screen.findByRole("button", { name: "Aceitar" });
    const held = heldRequest();
    server.use(
      http.get("*/api/contacts/:id", async () => {
        await held.held;
        return HttpResponse.json({ data: { ...bia, version, origin } });
      }),
    );
    const box = await dialog(false);
    await userEvent.click(box.getByRole("button", { name: "Aceitar pedido" }));
    expect(sent).toEqual([]);
    expect(box.queryByRole("listitem")).not.toBeInTheDocument();
    const live = document.querySelector("[aria-live=polite].space-y-3");
    expect(live).toBeInTheDocument();
    held.release();
    expect((await box.findAllByRole("listitem")).length).toBeGreaterThan(1);
    expect(live).toContainElement(box.getAllByRole("listitem")[0]);
  });

  it("waits for the network to say what happens to the customer, and accepts nothing before", async () => {
    team("caio");
    origin = { ...ofCaio, open_request: toAnswer };
    openRecord(broker);
    await screen.findByRole("button", { name: "Aceitar" });
    origin = { ...origin, assignee_id: "davi" };
    version = 4;
    onTestFinished(() => act(() => onlineManager.setOnline(true)));
    act(() => onlineManager.setOnline(false));
    const box = await dialog(false);
    await act(() => new Promise((done) => setTimeout(done, 50)));
    const accept = box.getByRole("button", { name: "Aceitar pedido" });
    expect(accept).toHaveAttribute("aria-disabled", "true");
    expect(box.queryByRole("listitem")).not.toBeInTheDocument();
    await userEvent.click(accept);
    expect(sent).toEqual([]);
    act(() => onlineManager.setOnline(true));
    expect(await box.findByText("Você deixa de ver este cliente na hora.")).toBeInTheDocument();
    expect(accept).toHaveAttribute("aria-disabled", "false");
  });

  it("closes and says why when the customer could not be read", async () => {
    origin = { ...ofCaio, open_request: { ...toAnswer, requested_by_id: "caio" } };
    openRecord();
    await screen.findByRole("button", { name: "Aceitar" });
    server.use(http.get("*/api/contacts/:id", () => refuse(500)));
    await press("Aceitar");
    const alert = await screen.findByText(/^Não foi possível concluir\./);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(sent).toEqual([]);
  });

  it("closes and says so when the customer changes with the question open", async () => {
    team("caio");
    origin = { ...ofCaio, open_request: toAnswer };
    openRecord(broker);
    await dialog();
    origin = { ...origin, assignee_id: "davi" };
    version = 4;
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O cliente mudou. Leia de novo antes de aceitar.");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(alert.parentElement).toHaveFocus());
    expect(sent).toEqual([]);
    const box = await dialog();
    expect(box.getByText("Você deixa de ver este cliente na hora.")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("keeps the request after a conflict, and leads to the repeated customer after a refusal", async () => {
    origin = { ...ofCaio, open_request: { ...toAnswer, requested_by_id: "caio" } };
    const answers = [
      () => refuse(409, "Outra versão", null, "conflict"),
      () => {
        origin = { ...origin, repeated: [{ id: "outro", name: "Beatriz Inventada", owner_id: null, assignee_id: "caio" }] };
        return refuse(409, "A imobiliária já tem um cadastro com este documento.", null, "refused");
      },
    ];
    server.use(http.post("*/api/ownership-requests/:id/accept", () => answers.shift()?.()));
    openRecord();
    const accept = async () => userEvent.click((await dialog()).getByRole("button", { name: "Aceitar pedido" }));
    await accept();
    expect(await screen.findByText("O cliente mudou. Confira e tente de novo.")).toBeInTheDocument();
    await accept();
    expect(await screen.findByText(/^A imobiliária já tem um cadastro/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Aceitar" })).toBeInTheDocument();
    await press("Ver cadastro repetido");
    expect(screen.getByRole("heading", { name: "Cadastro repetido" })).toHaveFocus();
  });

  it.each([
    ["Aceitar", "on opening", true],
    ["Aceitar", "while open", false],
    ["Recusar", "while open", false],
    ["Cancelar pedido", "while open", false],
  ])("%s says that the request is over when it goes away %s", async (button, _, before) => {
    team("caio");
    const can = { can_answer: button !== "Cancelar pedido", can_cancel: button === "Cancelar pedido" };
    origin = { ...ofCaio, open_request: { ...toAnswer, ...can } };
    openRecord(broker);
    await screen.findByRole("button", { name: button });
    const end = () => void (origin = { ...origin, open_request: null });
    if (before) end();
    await press(button);
    if (!before) {
      await screen.findByRole("alertdialog");
      end();
      document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
    }
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/^Este pedido não vale mais\.$/);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(alert.parentElement).toHaveFocus());
    expect(sent).toEqual([]);
  });

  it.each([
    ["accepted", () => new HttpResponse(null, { status: 204 }), /você não vê mais o cadastro\.$/],
    ["refused", () => refuse(429), /chegou depois que você saiu da página\./],
    ["not confirmed", () => refuse(500), /^Não deu para confirmar se o pedido foi aceito\./],
  ])("only says that it was %s to who already left the page, and keeps nothing of the customer", async (how, reply, said) => {
    team("caio");
    origin = { ...ofCaio, assignee_id: "davi", open_request: toAnswer };
    const held = heldRequest();
    server.use(
      http.post("*/api/ownership-requests/:id/accept", async () => {
        await held.held;
        return reply();
      }),
    );
    let client: QueryClient | undefined;
    function Page() {
      client = useQueryClient();
      const [left, setLeft] = useState(false);
      return (
        <>
          <button onClick={() => setLeft(true)}>Sair</button>
          {!left && <ContactPage id={bia.id} />}
          <Toaster />
        </>
      );
    }
    openRowsWhenShown();
    renderSignedIn(<Page />, broker, "agency");
    await userEvent.click((await dialog()).getByRole("button", { name: "Aceitar pedido" }));
    await screen.findByRole("button", { name: "Aceitando…" });
    await userEvent.click(screen.getByRole("button", { name: "Sair" }));
    held.release();
    expect(await screen.findByText(said)).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
    if (how === "accepted") {
      expect(client?.getQueryData(["customers", "contact", bia.id])).toBeUndefined();
      expect(screen.queryByText("Abrir ficha")).not.toBeInTheDocument();
      return;
    }
    expect(screen.getByText(/É de um cliente que você abriu antes\. Veja qual em “Abrir ficha”\.$/)).toBeInTheDocument();
    await userEvent.click(screen.getByText("Abrir ficha"));
    expect(push).toHaveBeenCalledWith(`/clientes/${bia.id}`);
  });

  it("says that the answer was lost without waiting for the network to come back", async () => {
    origin = { ...ofCaio, open_request: { ...open, can_answer: true } };
    server.use(http.post("*/api/ownership-requests/:id/:action", () => HttpResponse.error()));
    const { client } = openRecord();
    await press("Recusar");
    loseNetworkIn(client, "*/api/contacts/:id");
    await confirm("Recusar pedido");
    expect(await screen.findByText(/^Não deu para confirmar se o pedido foi recusado\./)).toBeInTheDocument();
    expect(onlineManager.isOnline()).toBe(false);
    expect(screen.getByRole("button", { name: "Recusar" })).toHaveAttribute("aria-disabled", "false");
  });

  it.each([
    ["a failure", () => refuse(500)],
    ["the network", () => HttpResponse.error()],
  ])("says that the answer was lost to %s also when the customer is not seen any more", async (_, reply) => {
    team("caio");
    origin = { ...ofCaio, assignee_id: "davi", open_request: toAnswer };
    server.use(
      http.post("*/api/ownership-requests/:id/accept", () => {
        server.use(http.get("*/api/contacts/:id", () => refuse(404, "Não encontrado", null, "not_found")));
        return reply();
      }),
    );
    openRecord(broker);
    await userEvent.click((await dialog()).getByRole("button", { name: "Aceitar pedido" }));
    const said = "Não deu para confirmar se o pedido foi aceito. Você não vê mais o cadastro deste cliente.";
    expect(await screen.findByText(said)).toBeInTheDocument();
    const title = await screen.findByRole("heading", { level: 1, name: "Não encontramos este cliente" });
    await waitFor(() => expect(title).toHaveFocus());
    expect(screen.queryByText("Abrir ficha")).not.toBeInTheDocument();
  });

  it("cannot accept without knowing who loses access", async () => {
    server.use(http.get("*/api/members", () => refuse(500)));
    origin = { ...ofCaio, open_request: { ...toAnswer, requested_by_id: "caio" } };
    openRecord();
    const box = await dialog(false);
    expect(await box.findByText("Não foi possível carregar os nomes.")).toBeInTheDocument();
    await userEvent.click(box.getByRole("button", { name: "Aceitar pedido" }));
    expect(sent).toEqual([]);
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

  it("says under the list that the names failed", async () => {
    server.use(http.get("*/api/members", () => refuse(500)));
    server.use(http.get("*/api/ownership-requests", () => list([row("1")])));
    openList();
    const failure = await screen.findByText("Não foi possível carregar os nomes.");
    expect((await screen.findByText("Bia Inventada")).compareDocumentPosition(failure)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });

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
        const query = new URL(request.url).searchParams;
        if (!query.has("answerable")) asked.push(query.get("status"));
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
    expect(read).not.toHaveBeenCalled();
    first.unmount();
    read.mockImplementation(() => list([row("1", { can_answer: true })], 7));
    customers("agency");
    const link = await screen.findByRole("link", { name: "Pedidos sobre quem trouxe, 7 para responder" });
    expect(link).toHaveTextContent("Pedidos (7)");
    expect(link).toHaveAttribute("href", "/clientes/pedidos");
  });
});
