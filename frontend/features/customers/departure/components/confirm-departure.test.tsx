import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { Activity, useState } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { freezePage } from "@/components/shared/freeze-page";
import { TermsPageNotice, TermsWatch } from "@/components/shared/terms-watch";
import { Toaster } from "@/components/ui/sonner";
import { ErasureWatch } from "@/features/customers/privacy/components/erasure-watch";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import type { DeparturePreview } from "../api/use-departure";
import { leaveEffect, removeEffect } from "./departure-texts";
import { LeavePage } from "./leave-page";
import { LeaveSection } from "./leave-section";
import { RemovePage } from "./remove-page";

const { leavePage, tellAccountChange, notFound, replaceDocument, route } = vi.hoisted(() => ({
  replaceDocument: vi.fn(),
  route: { path: "/" },
  leavePage: vi.fn(),
  tellAccountChange: vi.fn(),
  notFound: vi.fn(),
}));
vi.mock("next/navigation", () => ({ notFound, usePathname: () => route.path }));
vi.mock("@/lib/session", async (original) => ({ ...(await original<object>()), replaceDocument }));
vi.mock("@/lib/api/send", async (original) => ({ ...(await original<object>()), leavePage, tellAccountChange, confirmPerson: vi.fn() }));

const broker = ["customer:read", "customer:write", "customer:document"];
const admin = [...broker, "customer:manage", "member:write"];
const none = { data: [], total: 0 };
const noProperties: DeparturePreview["properties"] = { goes: none, held: none, stays: none, removed: 0, leaves_private_notes: false };
const base: DeparturePreview = {
  properties: noProperties,
  version: "v1",
  goes: { customers: 12, deals: 8 },
  held: { customers: 2, deals: 2 },
  stays: { customers: 5, deals: 3 },
  held_until: "2027-03-23",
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

const terms = (active_workspace_id: string | null) => ({
  version: "1.1",
  effective_on: "2027-01-15",
  outdated: true,
  owns_an_account: true,
  active_workspace_id,
});

let preview: DeparturePreview;
let sent: Record<string, unknown>[];
let reads: string[];
let answer: () => Response | Promise<Response>;
const done = () => HttpResponse.json({ data: { id: "saida" } }, { status: 201 });
const refuse = (status: number, code = "error", field: string | null = null, message = "Recusado", headers = {}) =>
  HttpResponse.json({ error: { code, field, message } }, { status, headers });

beforeEach(() => {
  leavePage.mockReset();
  tellAccountChange.mockReset();
  notFound.mockReset();
  replaceDocument.mockReset();
  route.path = "/";
  preview = base;
  sent = [];
  reads = [];
  answer = done;
  server.use(
    http.get("*/api/me", () => {
      reads.push("me");
      return refuse(500);
    }),
    http.get("*/api/departure-preview", () => {
      reads.push("preview");
      return HttpResponse.json({ data: preview });
    }),
    http.get("*/api/departure-preview/customers", () =>
      HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
    ),
    http.post("*/api/member-departures/start", async ({ request }) => {
      sent.push((await request.json()) as Record<string, unknown>);
      return answer();
    }),
  );
});
afterEach(() => {
  toast.dismiss();
});

const caio = { id: "caio", name: "Caio Teste" };
const openLeave = () => renderSignedIn(<><LeavePage /><Toaster /></>, broker, "agency");
const openRemove = () => {
  preview = { ...base, member: caio as DeparturePreview["member"] };
  return renderSignedIn(<><RemovePage memberId="caio" /><Toaster /></>, admin, "agency");
};
const stillCopy = () => {
  const { copies, restore } = freezePage();
  const text = copies.map((copy) => copy.outerHTML + [...copy.querySelectorAll("input")].map(({ value }) => value)).join();
  restore();
  return text;
};
const leaving = "Sair da imobiliária";
const ask = async (name = leaving) => {
  await userEvent.click(await screen.findByRole("button", { name }));
  return within(await screen.findByRole("dialog"));
};
const password = () => screen.getByLabelText("Senha atual");
const confirm = async (name = leaving) => {
  await userEvent.type(password(), "certa");
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name }));
};

it.each([
  [{ goes: { customers: 12, deals: 8 }, held: { customers: 2, deals: 2 } }, "Vão com você 12 clientes e 8 negócios que você vê. Ficam retidos 2 negócios.", "Saem 12 clientes e 8 negócios. Ficam retidos 2 negócios."],
  [{ goes: { customers: 1, deals: 0 }, held: { customers: 0, deals: 1 } }, "Vai com você 1 cliente, e nenhum negócio que você vê. Fica retido 1 negócio.", "Sai 1 cliente. Fica retido 1 negócio."],
  [{ goes: { customers: 2, deals: 0 }, held: { customers: 0, deals: 0 } }, "Vão com você 2 clientes, e nenhum negócio que você vê.", "Saem 2 clientes."],
  [{ goes: { customers: 0, deals: 3 }, held: { customers: 0, deals: 0 } }, "Vão com você 3 negócios que você vê, e nenhum cliente.", "Saem 3 negócios."],
  [{ goes: { customers: 0, deals: 1 }, held: { customers: 0, deals: 0 } }, "Vai com você 1 negócio que você vê, e nenhum cliente.", "Sai 1 negócio."],
  [{ goes: { customers: 0, deals: 0 }, held: { customers: 0, deals: 0 } }, "Nenhum cliente vai com você.", "Nenhum cliente sai da imobiliária."],
])("says what %o does", (counts, leave, remove) => {
  const amounts = { ...counts, properties: noProperties };
  expect(leaveEffect(amounts)).toBe(`Você perde o acesso na hora. ${leave}`);
  expect(removeEffect(amounts, "Caio")).toBe(`Caio perde o acesso na hora. ${remove}`);
});

it.each([
  [3, 0, "Vão com você 3 imóveis.", "Saem da imobiliária 3 imóveis."],
  [1, 2, "Vai com você 1 imóvel. Esperam a retenção acabar 2 imóveis.", "Sai da imobiliária 1 imóvel. Esperam a retenção acabar 2 imóveis."],
])("says in the confirmation that %i properties go and %i wait", (goes, held, leave, remove) => {
  const nobody = { customers: 0, deals: 0 };
  const properties = { ...noProperties, goes: { data: [], total: goes }, held: { data: [], total: held } };
  const amounts = { goes: nobody, held: nobody, properties };
  expect(leaveEffect(amounts)).toBe(`Você perde o acesso na hora. Nenhum cliente vai com você. ${leave}`);
  expect(removeEffect(amounts, "Caio")).toBe(`Caio perde o acesso na hora. Nenhum cliente sai da imobiliária. ${remove}`);
});

describe("leaving", () => {
  it("says what happens, sends the version that was read, and drops the account in every tab", async () => {
    openLeave();
    const sheet = await ask();
    expect(sheet.getByRole("heading", { name: "Sair de Conta Exemplo?" })).toHaveFocus();
    expect(sheet.getByRole("button", { name: leaving })).toHaveAccessibleDescription(
      "Você perde o acesso na hora. Vão com você 12 clientes e 8 negócios que você vê. Ficam retidos 2 negócios. Você não tem conta individual: os seus clientes esperam até você criar uma. Não dá para desfazer.",
    );
    expect(screen.queryByLabelText(/Código/)).not.toBeInTheDocument();
    await confirm();
    await waitFor(() =>
      expect(leavePage).toHaveBeenCalledWith("/configuracoes/seguranca/saidas/saida", "Você saiu de Conta Exemplo."),
    );
    expect(sent).toEqual([{ member_id: null, version: "v1", current_password: "certa" }]);
    expect(tellAccountChange).toHaveBeenCalledOnce();
  });

  it("takes the focus to the end of the page", async () => {
    openLeave();
    await userEvent.click(await screen.findByRole("button", { name: "Ir para o fim da página" }));
    expect(screen.getByRole("button", { name: leaving })).toHaveFocus();
  });

  it("sends nothing without the password, and empties it when it is wrong", async () => {
    openLeave();
    const sheet = await ask();
    await userEvent.click(sheet.getByRole("button", { name: leaving }));
    expect(await sheet.findByText("Preencha este campo.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    answer = () => refuse(422, "validation", "current_password", "Senha incorreta.");
    await confirm();
    expect(await sheet.findByText("Senha incorreta.")).toBeInTheDocument();
    expect(password()).toHaveValue("");
    expect(password()).toHaveFocus();
  });

  it("asks for the code only when the API does, and takes a recovery code", async () => {
    openLeave();
    await ask();
    answer = () => refuse(422, "validation", "code", "Digite o código.");
    await confirm();
    const code = await screen.findByLabelText("Código do aplicativo");
    expect(code).toHaveFocus();
    expect(password()).toHaveValue("certa");
    await userEvent.type(code, "123456");
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: leaving }));
    await waitFor(() => expect(sent.at(-1)).toMatchObject({ code: "123456" }));
    // A refused code empties both.
    await waitFor(() => expect(code).toHaveValue(""));
    expect(password()).toHaveValue("");
    await userEvent.click(screen.getByRole("button", { name: "Usar um código de recuperação" }));
    const recovery = screen.getByLabelText("Código de recuperação");
    expect(recovery).toHaveFocus();
    await userEvent.type(recovery, "abcd-efgh");
    answer = done;
    await confirm();
    await waitFor(() => expect(leavePage).toHaveBeenCalled());
    expect(sent.at(-1)).toMatchObject({ current_password: "certa", code: "abcd-efgh" });
  });

  it("reads the page again when it changed, and waits for a new click", async () => {
    openLeave();
    await ask();
    answer = () => refuse(409, "conflict");
    preview = { ...base, version: "v2", goes: { customers: 13, deals: 8 } };
    await confirm();
    const alert = await screen.findByText(
      "Algo mudou desde que você abriu esta página. Nada foi feito. Confira de novo antes de sair.",
    );
    await waitFor(() => expect(document.activeElement).toContainElement(alert));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByText("13 clientes e 8 negócios que você vê")).toBeInTheDocument();
    expect(sent).toHaveLength(1);
    answer = done;
    await ask();
    expect(password()).toHaveValue("");
    await confirm();
    await waitFor(() => expect(sent.at(-1)).toMatchObject({ version: "v2" }));
  });

  it("says that the new page did not load, instead of showing the old one as new", async () => {
    openLeave();
    await ask();
    answer = () => refuse(409, "conflict");
    server.use(http.get("*/api/departure-preview", () => refuse(500)));
    await confirm();
    expect(await screen.findByText(/Não foi possível carregar os dados novos: recarregue a página antes de sair\.$/)).toBeInTheDocument();
  });

  it("confirms what was on the page when it was asked, not what was read behind the sheet", async () => {
    const { client } = openLeave();
    const sheet = await ask();
    preview = { ...base, version: "v2", goes: { customers: 13, deals: 8 } };
    await act(() => client.refetchQueries({ queryKey: ["customers", "departure", "preview"] }));
    expect(sheet.getByText(/Vão com você 12 clientes/)).toBeInTheDocument();
    await confirm();
    await waitFor(() => expect(sent).toMatchObject([{ version: "v1" }]));
  });

  it.each([
    ["the message of a refusal", () => refuse(409, "refused", null, "Outra pessoa está mudando estes clientes."), "Outra pessoa está mudando estes clientes."],
    ["when to try again", () => refuse(429, "rate_limited", null, "x", { "Retry-After": "120" }), "Muitas tentativas. Tente de novo em 2 minutos."],
    ["the message of a daily limit", () => refuse(429, "daily_limit", null, "Você já fez 10 remoções hoje."), "Você já fez 10 remoções hoje."],
  ])("shows %s", async (_, refusal, text) => {
    answer = refusal;
    openLeave();
    await ask();
    await confirm();
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(password()).toHaveValue("");
    expect(leavePage).not.toHaveBeenCalled();
  });

  it("says where to see it when the answer is lost, and never sends again by itself", async () => {
    answer = () => HttpResponse.error();
    openLeave();
    const sheet = await ask();
    await confirm();
    expect(await sheet.findByText(/^Não deu para confirmar se você saiu\./)).toBeInTheDocument();
    expect(sheet.getByRole("link", { name: "Ver suas saídas" })).toHaveAttribute("href", "/configuracoes/seguranca/saidas");
    // The session says whether the account is gone, and then the page goes by itself.
    await waitFor(() => expect(reads).toContain("me"));
    // No connection: the other tabs would drop what was typed, and maybe nothing was done.
    expect(tellAccountChange).not.toHaveBeenCalled();
    expect(sent).toHaveLength(1);
    expect(password()).toHaveValue("");
  });

  it.each([
    ["tells the other tabs when the account is gone", { workspace: null }, 1],
    ["tells nobody when the account is still there", { workspace: { id: "conta", role: "broker", permissions: broker } }, 0],
    ["tells nobody when only the terms are waiting", { workspace: null, pending_terms: terms("conta") }, 0],
    ["tells the other tabs when the account is gone and the terms are waiting", { workspace: null, pending_terms: terms(null) }, 1],
  ])("after a lost answer, %s", async (_, session, times) => {
    answer = () => HttpResponse.error();
    let checks = 0;
    server.use(
      http.get("*/api/me", () => {
        checks += 1;
        return HttpResponse.json({ data: { id: "pessoa-ana", name: "Ana Exemplo", workspaces: [], ...session } });
      }),
    );
    openLeave();
    await ask();
    await confirm();
    await waitFor(() => expect(checks).toBeGreaterThan(1));
    expect(tellAccountChange).toHaveBeenCalledTimes(times);
  });

  it.each([
    ["the password was wrong", () => refuse(422, "validation", "current_password", "Senha incorreta."), "Senha incorreta."],
    ["the page changed", () => refuse(409, "conflict"), /^Algo mudou desde que você abriu esta página\./],
    ["the answer was lost", () => HttpResponse.error(), /^Não deu para confirmar se você saiu\./],
  ])("shows the answer before the new terms, when %s", async (_, response, text) => {
    let send: (response: Response) => void = () => {};
    answer = () => new Promise<Response>((resolve) => (send = resolve));
    server.use(
      http.get("*/api/me", () =>
        HttpResponse.json({ data: { id: "pessoa-ana", name: "Ana Exemplo", workspace: null, pending_terms: terms("conta") } }),
      ),
    );
    const page = () => (
      <TermsWatch>
        <TermsPageNotice />
        <LeavePage />
      </TermsWatch>
    );
    const { client, rerender } = renderSignedIn(page(), broker, "agency");
    await ask();
    await confirm();
    await waitFor(() => expect(sent).toHaveLength(1));
    // Coming back to the tab reads the person.
    await act(() => client.refetchQueries({ queryKey: currentUserKey }));
    expect(await screen.findByText("Os Termos de uso mudaram.")).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();

    send(response());
    expect(await screen.findByText(text)).toBeInTheDocument();
    await act(() => client.refetchQueries({ queryKey: currentUserKey }));
    expect(replaceDocument).not.toHaveBeenCalled();

    route.path = "/clientes";
    rerender(page());
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith(expect.stringMatching(/^\/novos-termos/)));
  });

  it("goes to the departures when it had been done before", async () => {
    answer = () => refuse(404);
    openLeave();
    await ask();
    await confirm();
    await waitFor(() =>
      expect(leavePage).toHaveBeenCalledWith("/configuracoes/seguranca/saidas", {
        warning: "Você já não faz parte de Conta Exemplo.",
      }),
    );
  });

  it.each(["Código do aplicativo", "Código de recuperação"])("does not leave the %s in the still copy of the page", async (label) => {
    answer = () => refuse(422, "validation", "code", "Digite o código.");
    openLeave();
    await ask();
    await confirm();
    await screen.findByLabelText("Código do aplicativo");
    if (label === "Código de recuperação") {
      await userEvent.click(screen.getByRole("button", { name: "Usar um código de recuperação" }));
    }
    await userEvent.type(screen.getByLabelText(label), "654321");
    expect(stillCopy()).not.toContain("654321");
    expect(screen.getByLabelText(label)).toHaveValue("654321");
  });

  it("does not leave the password in the still copy of the page", async () => {
    openLeave();
    await ask();
    await userEvent.type(password(), "segredo");
    await userEvent.click(screen.getByRole("button", { name: "Mostrar senha" }));
    expect(stillCopy()).not.toContain("segredo");
  });

  it("sends once also when the person goes away and comes back", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    answer = async () => {
      await held;
      return done();
    };
    let setShown: (shown: boolean) => void = () => {};
    function Pages() {
      const [shown, set] = useState(true);
      setShown = set;
      return (
        <Activity mode={shown ? "visible" : "hidden"}>
          <LeavePage />
        </Activity>
      );
    }
    renderSignedIn(<Pages />, broker, "agency");
    await ask();
    await confirm();
    await waitFor(() => expect(sent).toHaveLength(1));
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    act(() => setShown(false));
    act(() => setShown(true));
    const button = await screen.findByRole("button", { name: "Saindo…" });
    await userEvent.click(button);
    expect(screen.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    release();
    await waitFor(() => expect(leavePage).toHaveBeenCalledOnce());
    expect(sent).toHaveLength(1);
  });
});

describe("removing", () => {
  it("sends who leaves, and opens the record of the departure", async () => {
    openRemove();
    const sheet = await ask("Remover Caio Teste");
    expect(sheet.getByRole("button", { name: "Remover" })).toHaveAccessibleDescription(
      "Caio Teste perde o acesso na hora. Saem 12 clientes e 8 negócios. Ficam retidos 2 negócios. Não dá para desfazer.",
    );
    await confirm("Remover");
    await waitFor(() =>
      expect(leavePage).toHaveBeenCalledWith(
        "/configuracoes/membros/saidas/saida",
        "Caio Teste não faz mais parte da imobiliária.",
      ),
    );
    expect(sent).toEqual([{ member_id: "caio", version: "v1", current_password: "certa" }]);
    expect(tellAccountChange).not.toHaveBeenCalled();
  });

  it("goes back to Membros when the person had already left", async () => {
    answer = () => refuse(404);
    openRemove();
    await ask("Remover Caio Teste");
    await confirm("Remover");
    await waitFor(() =>
      expect(leavePage).toHaveBeenCalledWith("/configuracoes/membros", { warning: "Esta pessoa já não faz parte da conta." }),
    );
  });

  it("sends to Quem saiu when the answer is lost", async () => {
    answer = () => refuse(502);
    openRemove();
    const sheet = await ask("Remover Caio Teste");
    await confirm("Remover");
    expect(await sheet.findByRole("link", { name: "Ver quem saiu" })).toHaveAttribute("href", "/configuracoes/membros/saidas");
    expect(reads).not.toContain("me");
  });
});

describe("an answer that comes after the person went to another page", () => {
  it.each([
    ["a wrong password", () => refuse(422, "validation", "current_password", "Senha incorreta."), "Você não saiu de Conta Exemplo. Senha incorreta."],
    ["a missing code", () => refuse(422, "validation", "code", "Digite o código."), "Você não saiu de Conta Exemplo. Digite o código."],
    ["a change", () => refuse(409, "conflict"), "Você não saiu de Conta Exemplo. Algo mudou desde que você abriu a página. Confira de novo."],
    ["too many tries", () => refuse(429, "rate_limited", null, "x", { "Retry-After": "120" }), "Você não saiu de Conta Exemplo. Muitas tentativas. Tente de novo em 2 minutos."],
    ["nothing", () => HttpResponse.error(), "Não deu para confirmar se você saiu. Confira em Suas saídas antes de tentar de novo."],
  ])("says that it was not done, and why: %s", async (_, response, text) => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    answer = async () => {
      await held;
      return response();
    };
    const at = (mode: "visible" | "hidden") => (
      <>
        <Activity mode={mode}>
          <LeavePage />
        </Activity>
        <Toaster />
      </>
    );
    const { rerender } = renderSignedIn(at("visible"), broker, "agency");
    await ask();
    await confirm();
    rerender(at("hidden"));
    release();
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByText(/depois que você fechou/)).not.toBeInTheDocument();
  });
});

describe("customers who left with somebody", () => {
  const otherTab = new BroadcastChannel("customer-erasure");
  const heard = vi.fn();
  otherTab.onmessage = ({ data }) => heard(data);
  beforeEach(() => heard.mockReset());

  it.each([
    ["it is done", done],
    ["it had been done", () => refuse(404)],
    ["the answer is lost", () => HttpResponse.error()],
  ])("are read again in the other tabs when %s", async (_, response) => {
    answer = response;
    openRemove();
    await ask("Remover Caio Teste");
    await confirm("Remover");
    await waitFor(() => expect(heard).toHaveBeenCalledExactlyOnceWith({ id: "", reason: "departed" }));
  });

  it.each(["the sheet closes", "the person is already on another page"])("are forgotten here after a lost answer, when %s", async (when) => {
    const isAway = when !== "the sheet closes";
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    answer = async () => {
      if (isAway) await held;
      return HttpResponse.error();
    };
    preview = { ...base, member: caio as DeparturePreview["member"] };
    const at = (mode: "visible" | "hidden") => (
      <ErasureWatch>
        <Activity mode={mode}>
          <RemovePage memberId="caio" />
        </Activity>
        <Toaster />
      </ErasureWatch>
    );
    const { client, rerender } = renderSignedIn(at("visible"), admin, "agency");
    const kept = () => client.getQueryData(["customers", "contacts"]);
    client.setQueryData(["customers", "contacts"], [{ name: "Cliente Entregue" }]);
    await ask("Remover Caio Teste");
    await confirm("Remover");
    if (isAway) {
      rerender(at("hidden"));
      release();
    }
    await screen.findByText(/^Não deu para confirmar se Caio Teste saiu/);
    if (!isAway) {
      expect(kept()).toBeDefined();
      await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    }
    await waitFor(() => expect(kept()).toBeUndefined());
    expect(screen.queryByText(/não faz mais parte/)).not.toBeInTheDocument();
    if (!isAway) return;
    expect(screen.getAllByText(/^Não deu para confirmar/)).toHaveLength(1);
    route.path = "/clientes";
    rerender(at("hidden"));
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", {
        warning: "Não deu para confirmar se Caio Teste saiu da imobiliária. Confira em Quem saiu antes de tentar de novo.",
      }),
    );
  });

  it("are not said to have left when nothing was done", async () => {
    answer = () => refuse(422, "validation", "current_password", "Senha incorreta.");
    openRemove();
    await ask("Remover Caio Teste");
    await confirm("Remover");
    await screen.findByText("Senha incorreta.");
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(heard).not.toHaveBeenCalled();
  });

  it("are forgotten here when the person already went to another page, which stays", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    answer = async () => {
      await held;
      return done();
    };
    preview = { ...base, member: caio as DeparturePreview["member"] };
    const at = (isAway: boolean) => (
      <ErasureWatch>
        <Activity mode={isAway ? "hidden" : "visible"}>
          <RemovePage memberId="caio" />
        </Activity>
        {isAway && <input aria-label="Outra página" />}
        <Toaster />
      </ErasureWatch>
    );
    const { client, rerender } = renderSignedIn(at(false), admin, "agency");
    client.setQueryData(["customers", "contacts"], [{ name: "Cliente Entregue" }]);
    await ask("Remover Caio Teste");
    await confirm("Remover");
    rerender(at(true));
    await userEvent.type(screen.getByLabelText("Outra página"), "digitado");
    release();
    expect(await screen.findByText("Caio Teste não faz mais parte da imobiliária.")).toBeInTheDocument();
    expect(client.getQueryData(["customers", "contacts"])).toBeUndefined();
    expect(screen.getByLabelText("Outra página")).toHaveValue("digitado");
    expect(leavePage).not.toHaveBeenCalled();
  });
});

describe("while departures are off", () => {
  it.each([
    ["Sair", <LeavePage key="sair" />, broker],
    ["Remover", <RemovePage key="remover" memberId="caio" />, admin],
  ])("%s does not open by its address, and reads nothing", async (_, page, permissions) => {
    const { client, rerender } = renderSignedIn(<LeaveSection />, permissions, "agency");
    expect(screen.getByRole("link", { name: "Ver o que acontece" })).toHaveAttribute("href", "/configuracoes/membros/sair");
    act(() => void client.setQueryData(currentUserKey, (user: object | undefined) => ({ ...user, departures_enabled: false })));
    await waitFor(() => expect(screen.queryByRole("link")).not.toBeInTheDocument());
    rerender(page);
    expect(notFound).toHaveBeenCalled();
    expect(reads).toEqual([]);
  });
});
