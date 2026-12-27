import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { newAccountsFor } from "@/components/shared/account-kind";
import type { Account } from "@/components/shared/account-list";
import { AccountSwitcher } from "@/components/shared/account-switcher";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import { leavePage } from "@/lib/api/send";
import { keepLostAccount, signOut, useCurrentUser } from "@/lib/session";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { server } from "@/test/server";
import { SessionGuard } from "./session-guard";

vi.mock("next/navigation", async (original) => ({
  ...(await original<typeof import("next/navigation")>()),
  usePathname: () => window.location.pathname,
}));

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
  leavePage: vi.fn(),
}));

const a = { id: "conta-a", name: "Conta A", kind: "individual", role: "owner", is_suspended: false } as const;
const b = { id: "conta-b", name: "Conta B", kind: "agency", role: "admin", is_suspended: false } as const;
const rowA = "Conta A Conta individual · Titular";
const rowB = "Conta B Imobiliária · Administrador";
let switched: unknown[];
let status: number;

beforeEach(() => {
  vi.mocked(leavePage).mockReset();
  sessionStorage.clear();
  switched = [];
  status = 200;
  window.history.replaceState(null, "", "/");
  server.use(
    http.put("*/api/active-workspace", async ({ request }) => {
      switched.push(await request.json());
      return status === 200
        ? HttpResponse.json({ data: { id: "conta-b", role: "owner", permissions: [] } })
        : HttpResponse.json({ error: { code: "error", message: "Erro", field: null } }, { status });
    }),
  );
});

const wrap = (ui: React.ReactNode) =>
  render(
    <QueryClientProvider client={createQueryClient()}>
      {ui}
      <Toaster />
    </QueryClientProvider>,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));

describe("switcher", () => {
  it("only names the account of who has one", () => {
    wrap(<AccountSwitcher creatable={[]} accounts={[a]} activeId={a.id} side="left" />);
    expect(screen.getByText("Conta A").closest("p")).toHaveTextContent("Conta ativa: Conta A Conta individual");
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("offers new accounts also to who has a single one", async () => {
    wrap(<AccountSwitcher accounts={[a]} activeId={a.id} creatable={["agency"]} side="left" />);
    await press("Conta ativa: Conta A, Conta individual. Ver suas contas");
    expect(screen.getByRole("dialog", { name: "Suas contas" })).not.toHaveAccessibleDescription();
    await press("Criar imobiliária");
    expect(leavePage).toHaveBeenCalledWith("/criar-conta?tipo=imobiliaria");
  });

  it("asks once before leaving typed text for a new account", async () => {
    wrap(
      <>
        <AccountSwitcher accounts={[a, b]} activeId={a.id} creatable={["individual"]} side="left" />
        <main>
          <form>
            <textarea aria-label="Descrição" />
          </form>
        </main>
      </>,
    );
    await userEvent.type(screen.getByLabelText("Descrição"), "Texto");
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press("Criar conta individual");
    const question = await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
    expect(question).toHaveTextContent("Ao sair desta página, o que não foi salvo se perde.");
    expect(leavePage).not.toHaveBeenCalled();
    await press("Descartar e sair");
    expect(leavePage).toHaveBeenCalledWith("/criar-conta?tipo=individual");
    expect(switched).toEqual([]);
  });

  it.each([
    [[a], true, ["agency"]],
    [[a], false, []],
    [[b], false, ["individual"]],
    [[{ ...a, role: "assistant" as const }, b], true, ["agency", "individual"]],
    [[{ ...b, is_suspended: true }], false, ["individual"]],
    [[{ ...b, role: "owner" as const, is_suspended: true }], true, []],
  ])("knows what each person may create (%#)", (workspaces, agency_creation_enabled, kinds) => {
    const person = {
      id: "ana",
      name: "Ana",
      email: "",
      phone: "",
      workspaces,
      agency_creation_enabled,
      departures_enabled: false,
      properties_enabled: false,
      can_register_properties: false,
      developments_enabled: false,
      development_units_enabled: false,
      rental_months_enabled: false,
      rental_fees_enabled: false,
      contract_templates_enabled: false,
    };
    expect(newAccountsFor(person)).toEqual(kinds);
  });

  it("switches to the chosen account, and closes on the current one", async () => {
    wrap(<AccountSwitcher creatable={[]} accounts={[a, b]} activeId={a.id} side="left" />);
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press(/^Conta A/);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(switched).toEqual([]);
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press(rowB);
    await waitFor(() => expect(leavePage).toHaveBeenCalledWith("/"));
    expect(switched).toEqual([{ workspace_id: "conta-b" }]);
  });

  it.each([
    [500, "Não deu para confirmar se a conta foi trocada. Tente de novo."],
    [403, "Não foi possível trocar de conta. Tente de novo."],
    [404, "Não foi possível abrir esta conta."],
  ])("says why it did not switch after %i, and can try again", async (refusal, text) => {
    status = refusal;
    wrap(<AccountSwitcher creatable={[]} accounts={[a, b]} activeId={a.id} side="left" />);
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press(rowB);
    expect((await screen.findByText(text)).closest("[tabindex]")).toHaveFocus();
    expect(leavePage).not.toHaveBeenCalled();
    status = 200;
    await press(rowB);
    await waitFor(() => expect(leavePage).toHaveBeenCalled());
  });

  it("asks before discarding what was typed in the page", async () => {
    wrap(
      <>
        <AccountSwitcher creatable={[]} accounts={[a, b]} activeId={a.id} side="left" />
        <main>
          <form>
            <textarea aria-label="Descrição" />
          </form>
        </main>
      </>,
    );
    await userEvent.type(screen.getByLabelText("Descrição"), "Texto");
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press(rowB);
    const question = await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
    expect(question).toHaveTextContent("Ao trocar para Conta B, o que não foi salvo se perde.");
    await userEvent.click(within(question).getByRole("button", { name: "Continuar editando" }));
    expect(switched).toEqual([]);
    await press(rowB);
    await press("Descartar e trocar");
    await waitFor(() => expect(switched).toHaveLength(1));
  });

  it("knows the saved text of a field filled by the form after its focus", async () => {
    function Page() {
      const { register } = useForm({ defaultValues: { note: "Salva" } });
      return (
        <main>
          <form>
            <textarea aria-label="Descrição" autoFocus {...register("note")} />
          </form>
        </main>
      );
    }
    function Opening() {
      const [open, setOpen] = useState(false);
      return open ? <Page /> : <button onClick={() => setOpen(true)}>Editar</button>;
    }
    wrap(
      <>
        <AccountSwitcher creatable={[]} accounts={[a, b]} activeId={a.id} side="left" />
        <Opening />
      </>,
    );
    await press("Editar");
    expect(screen.getByLabelText("Descrição")).toHaveFocus();
    await userEvent.clear(screen.getByLabelText("Descrição"));
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press(rowB);
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(switched).toEqual([]);
  });

  it("asks when saved text was erased, and not when the typing was undone", async () => {
    wrap(
      <>
        <AccountSwitcher creatable={[]} accounts={[a, b]} activeId={a.id} side="left" />
        <main>
          <form>
            <input aria-label="Descrição" defaultValue="Salva" />
            <input aria-label="Buscar" type="search" />
          </form>
        </main>
      </>,
    );
    const field = screen.getByLabelText("Descrição");
    await userEvent.clear(field);
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press(rowB);
    await press("Continuar editando");
    await press("Fechar");
    await userEvent.type(field, "Salva");
    await userEvent.type(screen.getByLabelText("Buscar"), "Bia");
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press(rowB);
    await waitFor(() => expect(switched).toHaveLength(1));
  });

  it("says so when the only other account was lost, and keeps the focus on the page", async () => {
    let own = [a, b];
    server.use(
      http.get("*/api/me", () =>
        HttpResponse.json({
          data: { id: "ana", name: "Ana", workspace: { id: a.id, role: "owner", permissions: [] }, workspaces: own },
        }),
      ),
      http.put("*/api/active-workspace", () => {
        own = [a];
        return HttpResponse.json({ error: { code: "not_found", message: "Não encontrado.", field: null } }, { status: 404 });
      }),
    );
    function Page() {
      const { data } = useCurrentUser();
      return (
        <>
          {data && <AccountSwitcher creatable={[]} accounts={data.workspaces!} activeId={a.id} side="left" />}
          <main id="conteudo" tabIndex={-1} />
        </>
      );
    }
    wrap(<Page />);
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press(rowB);
    expect(await screen.findByText("Não foi possível abrir esta conta.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("button", { name: rowB })).not.toBeInTheDocument());
    expect(screen.getByText("Não foi possível abrir esta conta.")).toBeInTheDocument();
    await press("Fechar");
    await waitFor(() => expect(screen.getByRole("main")).toHaveFocus());
    expect(screen.getByText("Conta ativa:")).toBeInTheDocument();
  });

  it("tells accounts with the same name apart by kind and role", async () => {
    wrap(<AccountSwitcher creatable={[]} accounts={[a, { ...b, name: a.name }]} activeId={a.id} side="left" />);
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press("Conta A Imobiliária · Administrador");
    await waitFor(() => expect(switched).toEqual([{ workspace_id: "conta-b" }]));
  });

  it("asks when the page holds the browser from closing", async () => {
    const hold = (event: Event) => event.preventDefault();
    window.addEventListener("beforeunload", hold);
    wrap(<AccountSwitcher creatable={[]} accounts={[a, b]} activeId={a.id} side="left" />);
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    await press(rowB);
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    window.removeEventListener("beforeunload", hold);
    expect(switched).toEqual([]);
  });
});

function openGuard(active: string | null, workspaces: Account[] = [a, b]) {
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({
        data: { id: "ana", name: "Ana", workspace: active && { id: active, role: "owner", permissions: [] }, workspaces },
      }),
    ),
  );
  wrap(
    <SessionGuard>
      <p>Página da conta</p>
    </SessionGuard>,
  );
}

describe("choosing an account", () => {
  it.each([[[a, b]], [[b]]])("asks and never chooses, with %o", async (workspaces) => {
    openGuard(null, workspaces);
    expect(await screen.findByRole("heading", { name: "Escolha uma conta" })).toBeInTheDocument();
    expect(screen.queryByText("Página da conta")).not.toBeInTheDocument();
    expect(switched).toEqual([]);
    await press(rowB);
    await waitFor(() => expect(leavePage).toHaveBeenCalledWith("/"));
  });

  it("names the account that was lost", async () => {
    keepLostAccount("ana", "Conta C");
    openGuard(null);
    expect(await screen.findByRole("heading", { name: "Escolha outra conta" })).toBeInTheDocument();
    expect(screen.getByText("Você não tem mais acesso à conta Conta C.")).toBeInTheDocument();
  });
});

describe("a suspended account", () => {
  const suspendedB = { ...b, is_suspended: true };

  it.each(["/", "/clientes/1", "/financeiro", "/configuracoes/membros"])("takes the place of %s", async (path) => {
    window.history.replaceState(null, "", path);
    openGuard(b.id, [suspendedB]);
    expect(await screen.findByRole("heading", { level: 1, name: "Conta suspensa" })).toBeInTheDocument();
    expect(screen.getByText("Conta B")).toBeInTheDocument();
    expect(screen.getByText(/^Esta conta está suspensa\. Fale com o/)).toHaveTextContent(
      "Esta conta está suspensa. Fale com o suporte.",
    );
    expect(screen.queryByText("Página da conta")).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Abrir outra conta" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Segurança do seu acesso" })).toHaveAttribute("href", "/configuracoes/seguranca");
    expect(screen.getByRole("button", { name: "Sair" })).toBeInTheDocument();
  });

  it("opens another account, and offers no other suspended one", async () => {
    openGuard(b.id, [a, suspendedB, { ...b, id: "conta-c", name: "Conta C", is_suspended: true }]);
    await screen.findByRole("heading", { name: "Abrir outra conta" });
    expect(screen.queryByText("Conta C")).not.toBeInTheDocument();
    await press(rowA);
    await waitFor(() => expect(leavePage).toHaveBeenCalledWith("/"));
    expect(switched).toEqual([{ workspace_id: a.id }]);
  });

  it.each([
    ["who only takes part in it", suspendedB, true],
    ["its owner", { ...suspendedB, role: "owner" as const }, false],
  ])("offers an individual account or not to %s", async (_, account, offers) => {
    openGuard(account.id, [account]);
    await screen.findByRole("heading", { level: 1, name: "Conta suspensa" });
    const link = screen.queryByRole("link", { name: "Criar conta individual" });
    if (offers) expect(link).toHaveAttribute("href", "/criar-conta?tipo=individual");
    else expect(link).not.toBeInTheDocument();
  });

  it("leaves Segurança open", async () => {
    window.history.replaceState(null, "", "/configuracoes/seguranca");
    openGuard(b.id, [suspendedB]);
    expect(await screen.findByText("Página da conta")).toBeInTheDocument();
  });

  it("changes nothing while another one is active, and the list says it", async () => {
    openGuard(a.id, [a, suspendedB]);
    expect(await screen.findByText("Página da conta")).toBeInTheDocument();
    wrap(<AccountSwitcher accounts={[a, suspendedB]} activeId={a.id} creatable={[]} side="left" />);
    await press("Conta ativa: Conta A, Conta individual. Trocar de conta");
    expect(screen.getByRole("button", { name: `${rowB} · Suspensa` })).toBeInTheDocument();
  });
});

it("forgets the lost account when signing out", async () => {
  server.use(http.post("*/api/sign-out", () => new HttpResponse(null, { status: 204 })));
  keepLostAccount("ana", "Conta C");
  await signOut();
  expect(sessionStorage).toHaveLength(0);
});

describe("the link of the daily e-mail", () => {
  const visit = (conta: string) =>
    window.history.replaceState(null, "", `/financeiro/avisos?conta=${encodeURIComponent(conta)}&livro=x`);
  const address = () => window.location.pathname + window.location.search;

  it("opens the page of the active account and cleans the address", async () => {
    visit(a.id);
    openGuard(a.id);
    expect(await screen.findByText("Página da conta")).toBeInTheDocument();
    await waitFor(() => expect(address()).toBe("/financeiro/avisos?livro=x"));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("asks before changing the account in the link of the morning e-mail too", async () => {
    window.history.replaceState(null, "", `/agenda?conta=${b.id}`);
    openGuard(a.id);
    expect(await screen.findByRole("alertdialog")).toHaveTextContent("Abrir a conta");
    expect(address()).toBe(`/agenda?conta=${b.id}`);
  });

  it("keeps the question with the reason when that account was lost, and then cleans the address", async () => {
    visit(b.id);
    openGuard(a.id);
    await screen.findByRole("alertdialog");
    let reads = 0;
    server.use(
      http.get("*/api/me", () => {
        reads += 1;
        return HttpResponse.json({
          data: { id: "ana", name: "Ana", workspace: { id: a.id, role: "owner", permissions: [] }, workspaces: [a] },
        });
      }),
      http.put("*/api/active-workspace", () =>
        HttpResponse.json({ error: { code: "not_found", message: "Não encontrado.", field: null } }, { status: 404 }),
      ),
    );
    await press("Abrir a conta");
    await screen.findByText("Não foi possível abrir esta conta.");
    await waitFor(() => expect(reads).toBeGreaterThan(0));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    await press("Ficar na conta atual");
    await waitFor(() => expect(address()).toBe("/financeiro/avisos?livro=x"));
  });

  it("asks before opening another account, and stays when refused", async () => {
    visit(b.id);
    openGuard(a.id);
    const question = await screen.findByRole("alertdialog", { name: "Abrir a conta Conta B?" });
    expect(question).toHaveTextContent(
      "Este link é dessa conta (Imobiliária · Administrador). Você está em Conta A (Conta individual · Titular).",
    );
    expect(switched).toEqual([]);
    await press("Ficar na conta atual");
    await waitFor(() => expect(address()).toBe("/financeiro/avisos?livro=x"));
    expect(switched).toEqual([]);
  });

  it("does not switch while the question leaves after staying", async () => {
    holdLeavingSheets();
    visit(b.id);
    openGuard(a.id);
    const question = within(await screen.findByRole("alertdialog"));
    await press("Ficar na conta atual");
    await userEvent.click(question.getByRole("button", { name: "Abrir a conta" }));
    expect(question.queryByText("Trocando…")).not.toBeInTheDocument();
    expect(switched).toEqual([]);
  });

  it("switches only after the click", async () => {
    visit(b.id);
    openGuard(a.id);
    await press("Abrir a conta");
    await waitFor(() => expect(leavePage).toHaveBeenCalledWith("/financeiro/avisos?livro=x"));
    expect(switched).toEqual([{ workspace_id: "conta-b" }]);
  });

  it.each(["0193e0a0-0000-7000-8000-0000000000ff", "", "<b>x</b>"])("says the same for any unknown id: %s", async (id) => {
    visit(id);
    openGuard(a.id);
    expect(await screen.findByText("Não foi possível abrir este link.")).toBeInTheDocument();
    await waitFor(() => expect(address()).toBe("/financeiro/avisos?livro=x"));
    expect(switched).toEqual([]);
  });

  it("asks for the account first, and keeps the link", async () => {
    visit(b.id);
    openGuard(null);
    await press(rowA);
    await waitFor(() => expect(leavePage).toHaveBeenCalledWith("/financeiro/avisos?conta=conta-b&livro=x"));
  });

  it("is settled by choosing its own account", async () => {
    visit(b.id);
    openGuard(null);
    await press(rowB);
    await waitFor(() => expect(leavePage).toHaveBeenCalledWith("/financeiro/avisos?livro=x"));
  });

  it.each([
    ["an individual account", "/clientes/avisos", a, b, true],
    ["another agency", "/clientes/avisos", b, a, false],
    ["an individual account", "/clientes/apagamentos", a, b, true],
  ])("goes to the start page when staying in %s from %s", async (_, path, active, linked, leaves) => {
    window.history.replaceState(null, "", `${path}?conta=${linked.id}`);
    openGuard(active.id);
    await screen.findByRole("alertdialog");
    await press("Ficar na conta atual");
    await waitFor(() => expect(address()).toBe(path));
    expect(vi.mocked(leavePage).mock.calls).toEqual(leaves ? [["/"]] : []);
    expect(switched).toEqual([]);
  });

  it("of the notices opens its account at the same page", async () => {
    window.history.replaceState(null, "", `/clientes/avisos?conta=${b.id}`);
    openGuard(a.id);
    await press("Abrir a conta");
    await waitFor(() => expect(leavePage).toHaveBeenCalledWith("/clientes/avisos"));
  });

  it("is malformed when repeated", async () => {
    window.history.replaceState(null, "", `/financeiro/avisos?conta=${b.id}&conta=${b.id}`);
    openGuard(a.id);
    expect(await screen.findByText("Não foi possível abrir este link.")).toBeInTheDocument();
    await waitFor(() => expect(address()).toBe("/financeiro/avisos"));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("is ignored on other pages", async () => {
    window.history.replaceState(null, "", "/clientes?conta=conta-b");
    openGuard(a.id);
    expect(await screen.findByText("Página da conta")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });
});
