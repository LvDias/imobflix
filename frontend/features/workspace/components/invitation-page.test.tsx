import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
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
    data: { workspace_name: "Corretora Exemplo", workspace_kind: "individual", role: "assistant", viewer: "recipient", ...changes },
  });
const accept = (respond: () => Response) => http.post(`${url}/accept`, respond);
const title = "Convite para Corretora Exemplo";

beforeEach(() => {
  window.history.replaceState(null, "", "/convite");
  server.use(signedIn(), http.get(url, () => invitation()));
});
afterEach(() => vi.mocked(replaceDocument).mockReset());

describe("InvitationPage", () => {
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

  it.each([
    ["assistant", "/"],
    ["broker", "/configuracoes/perfil?etapa=identificacao"],
  ] as const)("accepts as %s only on click and goes to %s", async (role, path) => {
    const accepted = vi.fn(() => HttpResponse.json({ data: { id: "conta", name: "Corretora Exemplo", role } }));
    server.use(http.get(url, () => invitation({ role })), accept(accepted));
    renderPage(<InvitationPage />);
    const button = await screen.findByRole("button", { name: "Aceitar convite" });
    expect(accepted).not.toHaveBeenCalled();
    await userEvent.click(button);
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith(path, "Agora você participa da conta Corretora Exemplo."),
    );
    expect(accepted).toHaveBeenCalledOnce();
  });

  it("forgets the invitation with Agora não", async () => {
    const dismissed = vi.fn(() => new HttpResponse(null, { status: 204 }));
    server.use(http.delete(url, dismissed));
    renderPage(<InvitationPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Agora não" }));
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
    expect(dismissed).toHaveBeenCalledOnce();
  });

  it("says that the person already has an account only when accepting", async () => {
    server.use(signedIn({ id: "outra", role: "owner", permissions: [] }), accept(() => fail(409)));
    renderPage(<InvitationPage />);
    const button = await screen.findByRole("button", { name: "Aceitar convite" });
    expect(screen.queryByText(/já participa/)).not.toBeInTheDocument();
    await userEvent.click(button);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Você já participa de uma conta. Por enquanto, cada pessoa pode participar de uma só.",
    );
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
});
