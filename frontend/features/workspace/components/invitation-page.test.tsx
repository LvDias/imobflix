import { QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { currentUserKey, replaceDocument } from "@/lib/session";
import { ContinueSignUp } from "@/features/sign-up/components/continue-sign-up";
import { server } from "@/test/server";
import type { OpenedInvitation } from "../api/use-opened-invitation";
import { InvitationPage } from "./invitation-page";
import { fail, renderPage, signedIn, signedOut } from "./test-support";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));
vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

const url = "*/api/opened-invitation";
const invitation = (changes: Partial<OpenedInvitation> = {}) =>
  HttpResponse.json({
    data: { id: "convite-a", kind: "member", workspace_name: "Corretora Exemplo", workspace_kind: "individual", role: "assistant", viewer: "recipient", ...changes },
  });
const ownAccount = (viewer: OpenedInvitation["viewer"] = "recipient") =>
  HttpResponse.json({ data: { id: "convite-b", kind: "own_account", viewer } });
const accept = (respond: () => Response) => http.post(`${url}/accept`, respond);
const title = "Convite para Corretora Exemplo";

beforeEach(() => {
  window.history.replaceState(null, "", "/convite");
  server.use(signedIn(), http.get(url, () => invitation()));
});
afterEach(() => vi.mocked(replaceDocument).mockReset());

describe("an invitation only to create an account", () => {
  const own = { id: "conta-a", name: "Conta A", kind: "individual", role: "owner", is_suspended: false } as const;
  const team = { ...own, id: "conta-b", name: "Conta B", role: "broker" } as const;
  let forgotten: number;

  beforeEach(() => {
    forgotten = 0;
    server.use(
      http.get(url, () => ownAccount()),
      http.delete(url, () => {
        forgotten += 1;
        return new HttpResponse(null, { status: 204 });
      }),
    );
  });

  it("offers the sign-up first, and never to accept", async () => {
    server.use(signedOut(), http.get(url, () => ownAccount("signed_out")));
    renderPage(<InvitationPage />);
    expect(await screen.findByRole("heading", { level: 1, name: "Convite para criar a sua conta" })).toBeInTheDocument();
    expect(screen.getByText(/^A conta é só sua: quem convidou não vê o que você cadastra/)).toBeInTheDocument();
    expect(screen.getAllByRole("link").map((link) => link.textContent)).toEqual(["Fazer cadastro", "Entrar"]);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it.each([
    ["has no account", [], "Criar minha conta", ["Criar minha conta"], "/criar-conta?convite=conta"],
    ["only takes part in one", [team], "Criar conta individual", ["Criar conta individual", "Agora não"], "/criar-conta?tipo=individual"],
    ["gives it up", [team], "Agora não", ["Criar conta individual", "Agora não"], "/"],
    ["already has their own", [own], "Ir para o Início", ["Ir para o Início"], "/"],
  ])("is forgotten before leaving, by who %s", async (_, workspaces, chosen, buttons, path) => {
    server.use(signedIn(workspaces[0] ? { id: workspaces[0].id, role: workspaces[0].role, permissions: [] } : null, workspaces));
    renderPage(<InvitationPage />);
    const button = await screen.findByRole("button", { name: chosen });
    expect(screen.getAllByRole("button").map((each) => each.textContent)).toEqual(buttons);
    expect(forgotten).toBe(0);
    await userEvent.click(button);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith(path));
    expect(forgotten).toBe(1);
  });

  it("stays with the reason when it could not be forgotten", async () => {
    server.use(http.delete(url, () => fail(429)));
    renderPage(<InvitationPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Criar minha conta" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it.each([
    ["Aceitar convite", "Nada foi aceito"],
    ["Agora não", "Nada foi recusado"],
  ])("opened in another tab, %s answers nothing and says so of the first", async (name, text) => {
    server.use(http.get(url, () => invitation()), accept(() => fail(409, null, "Outro", "invitation_changed")));
    renderPage(<InvitationPage />);
    const button = await screen.findByRole("button", { name });
    server.use(http.get(url, () => ownAccount()));
    await userEvent.click(button);
    expect(await screen.findByRole("heading", { level: 1, name: text })).toBeInTheDocument();
    expect(screen.getByText(/o da conta Corretora Exemplo, abra o link dele de novo\.$/)).toBeInTheDocument();
    expect(forgotten).toBe(0);
  });
});

describe("InvitationPage", () => {
  it.each([
    ["to join an account", () => invitation({ viewer: "signed_out" })],
    ["only to create an account", () => ownAccount("signed_out")],
  ])("%s, offers who is signed out to go on with the sign-up already started", async (_, answer) => {
    server.use(
      signedOut(),
      http.get(url, answer),
      http.get("*/api/sign-ups/current", () => HttpResponse.json({ data: { completed: false } })),
    );
    renderPage(<InvitationPage continueSignUp={<ContinueSignUp />} />);
    const link = await screen.findByRole("link", { name: "Continuar de onde parei" });
    expect(link).toHaveAttribute("href", "/cadastro/verificacao");
    expect(screen.getByRole("link", { name: "Fazer cadastro" })).toBeInTheDocument();
  });

  it("speaks of no sign-up when there is none, nor to who is signed in", async () => {
    let asked = 0;
    server.use(
      http.get("*/api/sign-ups/current", () => {
        asked += 1;
        return fail(401);
      }),
    );
    const { unmount } = renderPage(<InvitationPage continueSignUp={<ContinueSignUp />} />);
    await screen.findByRole("button", { name: "Aceitar convite" });
    expect(asked).toBe(0);
    unmount();
    server.use(signedOut(), http.get(url, () => ownAccount("signed_out")));
    renderPage(<InvitationPage continueSignUp={<ContinueSignUp />} />);
    await screen.findByRole("link", { name: "Fazer cadastro" });
    await waitFor(() => expect(asked).toBe(1));
    expect(screen.queryByText("Você tem um cadastro em andamento.")).not.toBeInTheDocument();
  });

  it("sends the token of the link once it knows the person, and takes it out of the address", async () => {
    const calls: string[] = [];
    server.use(
      http.get("*/api/me", () => {
        calls.push("me");
        return fail(401);
      }),
      http.post(url, async ({ request }) => {
        calls.push(JSON.stringify(await request.json()));
        return invitation({ viewer: "signed_out" });
      }),
    );
    window.history.replaceState(null, "", "/convite#token=abc.def");
    renderPage(<InvitationPage />);
    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeInTheDocument();
    expect(calls).toEqual(["me", '{"token":"abc.def"}']);
    expect(window.location.href).toMatch(/\/convite$/);
  });

  it("says where to accept the new terms when joining is refused for them", async () => {
    server.use(accept(() => fail(403, null, "Erro", "terms_outdated")));
    renderPage(<InvitationPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Aceitar convite" }));
    expect((await screen.findByText("Nada foi salvo.")).closest("[data-terms-refusal]")).toHaveFocus();
    expect(screen.getByRole("link", { name: /Ver e aceitar/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: title })).toBeInTheDocument();
  });

  it("keeps the token for a retry after a failure", async () => {
    const tokens: unknown[] = [];
    let status = 422;
    server.use(
      http.post(url, async ({ request }) => {
        tokens.push(await request.json());
        return status === 200 ? invitation() : fail(status);
      }),
    );
    window.history.replaceState(null, "", "/convite#token=abc");
    renderPage(<InvitationPage />);
    const retry = await screen.findByRole("button", { name: "Tentar novamente" });
    status = 200;
    await userEvent.click(retry);
    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeInTheDocument();
    expect(tokens).toEqual([{ token: "abc" }, { token: "abc" }]);
  });

  it("says that a joined individual account keeps every customer, and nothing yet for an agency", async () => {
    const keeps = /^Quem tem acesso a clientes nesta conta vê todos eles, inclusive os que você cadastrar\./;
    const { unmount } = renderPage(<InvitationPage />);
    expect(await screen.findByText(keeps)).toBeInTheDocument();
    unmount();
    server.use(http.get(url, () => invitation({ workspace_kind: "agency", role: "broker" })));
    renderPage(<InvitationPage />);
    expect(await screen.findByText("Você terá o papel de Corretor.")).toBeInTheDocument();
    expect(screen.queryByText(keeps)).not.toBeInTheDocument();
  });

  it("offers sign-in, which comes back here, and sign-up to someone signed out", async () => {
    server.use(signedOut(), http.get(url, () => invitation({ viewer: "signed_out" })));
    renderPage(<InvitationPage />);
    expect(await screen.findByText(/^O convite é para o papel de Assistente\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Entrar" })).toHaveAttribute("href", "/entrar?voltar=%2Fconvite");
    expect(screen.getByRole("link", { name: "Fazer cadastro" })).toHaveAttribute("href", "/cadastro");
    expect(screen.queryByRole("button", { name: "Aceitar convite" })).not.toBeInTheDocument();
  });

  it("tells someone with another e-mail to sign out, without showing which e-mail", async () => {
    server.use(
      http.get(url, () => invitation({ viewer: "other_email" })),
      http.post("*/api/sign-out", () => new HttpResponse(null, { status: 204 })),
    );
    const { container } = renderPage(<InvitationPage />);
    expect(await screen.findByText(/^Este convite foi enviado para outro e-mail\./)).toBeInTheDocument();
    expect(container).not.toHaveTextContent("@");
    await userEvent.click(screen.getByRole("button", { name: "Sair" }));
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar?voltar=%2Fconvite"));
  });

  it.each(["assistant", "broker"] as const)("accepts as %s only on click and goes to Início", async (role) => {
    const accepted = vi.fn();
    server.use(
      http.get(url, () => invitation({ role })),
      http.post(`${url}/accept`, async ({ request }) => {
        accepted(await request.text());
        return HttpResponse.json({ data: { id: "conta", name: "Corretora Exemplo", role } });
      }),
    );
    renderPage(<InvitationPage />);
    const button = await screen.findByRole("button", { name: "Aceitar convite" });
    expect(accepted).not.toHaveBeenCalled();
    await userEvent.click(button);
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith("/", "Agora você participa da conta Corretora Exemplo."),
    );
    expect(accepted.mock.calls).toEqual([['{"invitation_id":"convite-a"}']]);
  });

  it("forgets the invitation with Agora não", async () => {
    const dismissed = vi.fn(() => new HttpResponse(null, { status: 204 }));
    server.use(http.delete(url, dismissed));
    renderPage(<InvitationPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Agora não" }));
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
    expect(dismissed).toHaveBeenCalledOnce();
  });

  it.each([
    [500, 0],
    [404, 1],
    [409, 1],
  ])("reads the kept invitation before forgetting it: %i", async (status, forgotten) => {
    const dismissed = vi.fn(() => new HttpResponse(null, { status: 204 }));
    server.use(http.delete(url, dismissed));
    renderPage(<InvitationPage />);
    const button = await screen.findByRole("button", { name: "Agora não" });
    server.use(http.get(url, () => fail(status)));
    await userEvent.click(button);
    if (forgotten) await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
    else expect(await screen.findByRole("alert")).toHaveTextContent("Não foi possível concluir.");
    expect(dismissed).toHaveBeenCalledTimes(forgotten);
  });

  it("never says that accepting failed when the answer was lost", async () => {
    server.use(accept(() => fail(500)));
    renderPage(<InvitationPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Aceitar convite" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se o convite foi aceito. Toque de novo em Aceitar convite: se já foi, avisamos aqui.",
    );
    server.use(accept(() => fail(409)));
    await userEvent.click(screen.getByRole("button", { name: "Aceitar convite" }));
    expect(await screen.findByText(/^Você já participa desta conta\./)).toBeInTheDocument();
  });

  it("says that the person is already in this account only when accepting", async () => {
    server.use(signedIn({ id: "outra", role: "owner", permissions: [] }), accept(() => fail(409)));
    renderPage(<InvitationPage />);
    const button = await screen.findByRole("button", { name: "Aceitar convite" });
    expect(screen.queryByText(/já participa/)).not.toBeInTheDocument();
    await userEvent.click(button);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Você já participa desta conta. Ela aparece na sua lista de contas.",
    );
    expect(screen.queryByRole("button", { name: "Agora não" })).not.toBeInTheDocument();
    const home = screen.getByRole("button", { name: "Ir para o Início" });
    expect(home).toHaveFocus();
    await userEvent.click(home);
    expect(replaceDocument).toHaveBeenCalledWith("/");
  });

  it.each([
    ["with one open", "outra", ["Abrir a conta", "Ficar na conta atual"]],
    ["with none open", null, ["Abrir a conta"]],
  ])("keeps the current account of who has another, %s", async (_, active, buttons) => {
    const other = { id: "outra", name: "Conta A", kind: "individual", role: "owner", is_suspended: false } as const;
    server.use(
      signedIn(active ? { id: active, role: "owner", permissions: [] } : null, [other]),
      accept(() => HttpResponse.json({ data: { id: "conta", name: "Corretora Exemplo", role: "assistant" } })),
    );
    renderPage(<InvitationPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Aceitar convite" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Convite aceito" })).toHaveFocus();
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(buttons);
    expect(screen.getByRole("button", { name: "Abrir a conta" })).toHaveAccessibleDescription(
      "Corretora Exemplo Conta individual · Assistente",
    );
    expect(screen.queryByText(/Você continua na conta atual até trocar\./) !== null).toBe(active !== null);
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("says so to who opens the link of an invitation they have already accepted", async () => {
    server.use(http.post(url, () => fail(409, null, "Erro", "conflict")));
    window.history.replaceState(null, "", "/convite#token=usado");
    renderPage(<InvitationPage />);
    expect(await screen.findByRole("heading", { level: 1, name: "Você já aceitou este convite" })).toBeInTheDocument();
    expect(screen.getByText("Você já participa da conta, e ela aparece na sua lista.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tentar novamente" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ir para o Início" }));
    expect(replaceDocument).toHaveBeenCalledWith("/");
  });

  it("goes on as a first account when the person is read again after joining", async () => {
    let joined = false;
    const account = { id: "conta", name: "Corretora Exemplo", kind: "individual", role: "assistant" } as const;
    server.use(
      http.get("*/api/me", () =>
        HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspaces: joined ? [account] : [] } }),
      ),
      accept(() => {
        joined = true;
        return HttpResponse.json({ data: { id: account.id, name: account.name, role: account.role } });
      }),
    );
    const client = createQueryClient();
    render(
      <QueryClientProvider client={client}>
        <InvitationPage />
      </QueryClientProvider>,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Aceitar convite" }));
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", "Agora você participa da conta Corretora Exemplo."));
    await act(async () => {
      await client.refetchQueries({ queryKey: currentUserKey });
      await new Promise((done) => setTimeout(done, 20));
    });
    expect(client.getQueryData(currentUserKey)).toMatchObject({ workspaces: [account] });
    expect(screen.getByRole("button", { name: "Aceitando…" })).toBeInTheDocument();
  });

  it("leads who is signed in from an invitation that no longer works to Início, which creates the account", async () => {
    server.use(http.get(url, () => fail(404)));
    renderPage(<InvitationPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ir para o Início" }));
    expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/");
  });

  it("leads who is signed out from an invitation that no longer works to the sign-in", async () => {
    server.use(signedOut(), http.get(url, () => fail(404)));
    renderPage(<InvitationPage />);
    expect(await screen.findByRole("heading", { level: 1, name: "Este convite não vale mais" })).toBeInTheDocument();
    expect(screen.getByText("Já fez seu cadastro? Entre com seu e-mail e senha.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Entrar" })).toHaveAttribute("href", "/entrar");
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("uses one text for every invitation that no longer works, also when it dies while open", async () => {
    let valid = true;
    server.use(
      http.get(url, () => (valid ? invitation() : fail(404))),
      accept(() => {
        valid = false;
        return fail(404);
      }),
    );
    renderPage(<InvitationPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Aceitar convite" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Este convite não vale mais" })).toBeInTheDocument();
    expect(screen.getByText("Peça um novo a quem convidou você.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aceitar convite" })).not.toBeInTheDocument();
  });

  describe("to an agency", () => {
    const rule = { text_version: 1, hold_days: 90 };
    const agency = (terms: OpenedInvitation["rule"] = rule) =>
      http.get(url, () => invitation({ workspace_kind: "agency", role: "broker", rule: terms }));
    const box = (days = "90\u00a0dias") =>
      screen.findByRole("checkbox", { name: `Li e aceito esta regra. O prazo dos negócios retidos é de ${days}.` });
    const click = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
    const sent = () => {
      const bodies: unknown[] = [];
      const record = (respond: () => Response) =>
        http.post(`${url}/accept`, async ({ request }) => {
          bodies.push(await request.json());
          return respond();
        });
      return { bodies, record };
    };
    const joined = () => HttpResponse.json({ data: { id: "conta", name: "Corretora Exemplo", role: "broker" } });

    it("joins only with the box ticked, and sends what the page showed", async () => {
      const { bodies, record } = sent();
      server.use(agency(), record(joined));
      renderPage(<InvitationPage />);
      expect(await box()).not.toBeChecked();
      expect(screen.getByRole("heading", { level: 2, name: "Negócios retidos: até 90\u00a0dias" })).toBeInTheDocument();
      await click("Aceitar convite");
      expect(await box()).toHaveFocus();
      expect(await box()).toHaveAccessibleDescription("Marque a caixa para aceitar o convite.");
      expect(bodies).toEqual([]);
      await userEvent.click(await box());
      await click("Aceitar convite");
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(bodies).toEqual([{ invitation_id: "convite-a", rule: { accepted: true, text_version: 1, hold_days: 90 } }]);
    });

    it("shows the new deadline, unticked, when it changed while the page was open", async () => {
      const { bodies, record } = sent();
      server.use(
        agency(),
        record(() => {
          server.use(agency({ text_version: 1, hold_days: 30 }), record(joined));
          return fail(422, "hold_days");
        }),
      );
      renderPage(<InvitationPage />);
      await userEvent.click(await box());
      await click("Aceitar convite");
      expect(await box("30\u00a0dias")).not.toBeChecked();
      const alert = screen.getByRole("alert");
      expect(alert).toHaveTextContent("A regra mudou. Leia de novo antes de aceitar.");
      expect(alert.parentElement).toHaveFocus();
      await userEvent.click(await box("30\u00a0dias"));
      await click("Aceitar convite");
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(bodies.at(-1)).toEqual({ invitation_id: "convite-a", rule: { accepted: true, text_version: 1, hold_days: 30 } });
    });

    const other = { id: "convite-b", workspace_name: "Imobiliária Outra", workspace_kind: "agency", role: "broker" } as const;
    const terms = { text_version: 1, hold_days: 90 };
    const moved = (start: string, verb: string) =>
      `${start} Você abriu outro convite neste navegador, e esta página agora mostra o da conta Imobiliária Outra. Para ${verb} o anterior, abra o link dele de novo.`;

    it("accepts nothing when another tab opened another invitation, and shows that one unticked", async () => {
      const { bodies, record } = sent();
      const opened: string[] = [];
      server.use(
        http.post(url, () => {
          opened.push("link");
          return invitation({ workspace_kind: "agency", role: "broker", rule: terms });
        }),
        http.get(url, () => {
          opened.push("kept");
          return invitation({ ...other, rule: terms });
        }),
        record(() => {
          server.use(record(joined));
          return fail(409, null, "Erro", "invitation_changed");
        }),
      );
      window.history.replaceState(null, "", "/convite#token=a");
      renderPage(<InvitationPage />);
      await userEvent.click(await box());
      await click("Aceitar convite");
      expect(await screen.findByRole("heading", { level: 1, name: "Convite para Imobiliária Outra" })).toBeInTheDocument();
      const alert = await screen.findByRole("alert");
      expect(alert).toHaveTextContent(moved("Nada foi aceito.", "aceitar"));
      expect(alert.parentElement).toHaveFocus();
      expect(opened).toEqual(["link", "kept"]);
      expect(await box()).not.toBeChecked();
      await click("Aceitar convite");
      expect(bodies).toHaveLength(1);
      expect(screen.getByText("Marque a caixa para aceitar o convite.")).toBeInTheDocument();
      expect(screen.getByRole("alert")).toHaveTextContent("Nada foi aceito.");
      await userEvent.click(await box());
      await click("Aceitar convite");
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(bodies).toEqual([
        { invitation_id: "convite-a", rule: { accepted: true, ...terms } },
        { invitation_id: "convite-b", rule: { accepted: true, ...terms } },
      ]);
    });

    it.each([
      ["already accepted", () => fail(409)],
      ["no longer valid", () => fail(404)],
      ["to another e-mail", () => invitation({ ...other, viewer: "other_email" })],
    ])("never says that the one asked about was accepted when the other is %s", async (_, kept) => {
      server.use(
        agency(),
        accept(() => {
          server.use(http.get(url, kept));
          return fail(409, null, "Erro", "invitation_changed");
        }),
      );
      renderPage(<InvitationPage />);
      await userEvent.click(await box());
      await click("Aceitar convite");
      expect(await screen.findByRole("heading", { level: 1, name: "Nada foi aceito" })).toHaveFocus();
      expect(
        screen.getByText(
          "Você abriu outro convite neste navegador. Para aceitar o da conta Corretora Exemplo, abra o link dele de novo.",
        ),
      ).toBeInTheDocument();
      expect(screen.queryByText(/já aceitou|não vale mais|outro e-mail/)).not.toBeInTheDocument();
      await click("Ir para o Início");
      expect(replaceDocument).toHaveBeenCalledWith("/");
    });

    it("keeps the invitation of another e-mail when refusing the one the page shows", async () => {
      const dismissed = vi.fn(() => new HttpResponse(null, { status: 204 }));
      server.use(agency(), http.delete(url, dismissed));
      renderPage(<InvitationPage />);
      await box();
      server.use(http.get(url, () => invitation({ ...other, viewer: "other_email" })));
      await click("Agora não");
      expect(await screen.findByRole("heading", { level: 1, name: "Nada foi recusado" })).toBeInTheDocument();
      expect(screen.getByText(/Para recusar o da conta Corretora Exemplo, abra o link dele de novo\./)).toBeInTheDocument();
      expect(dismissed).not.toHaveBeenCalled();
    });

    it("does not refuse the invitation of another tab, only what the page shows", async () => {
      const dismissed = vi.fn(() => new HttpResponse(null, { status: 204 }));
      server.use(agency(), http.delete(url, dismissed));
      renderPage(<InvitationPage />);
      await userEvent.click(await box());
      server.use(http.get(url, () => invitation({ ...other, rule: terms })));
      await click("Agora não");
      const alert = await screen.findByRole("alert");
      expect(alert).toHaveTextContent(moved("Nada foi recusado.", "recusar"));
      expect(await box()).not.toBeChecked();
      expect(dismissed).not.toHaveBeenCalled();
      await click("Agora não");
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
      expect(dismissed).toHaveBeenCalledOnce();
    });

    it("asks to reload, and accepts nothing, when the API wants a text this page does not have", async () => {
      server.use(agency({ text_version: 2, hold_days: 90 }));
      renderPage(<InvitationPage />);
      expect(await screen.findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
      expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Aceitar convite" })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Agora não" })).toBeInTheDocument();
    });

    it("says why nobody joins an agency without a deadline", async () => {
      server.use(agency(null), accept(() => fail(409, null, "Esta imobiliária ainda não definiu o prazo.", "refused")));
      renderPage(<InvitationPage />);
      await click("Aceitar convite");
      expect(await screen.findByRole("alert")).toHaveTextContent("Esta imobiliária ainda não definiu o prazo.");
      expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    });
  });
});
