import { readdirSync } from "node:fs";
import { QueryClientProvider, useQuery } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppShell } from "@/components/shared/app-shell";
import { createQueryClient } from "@/components/shared/providers";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { currentUserKey, replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { SessionGuard } from "./session-guard";

vi.mock("next/navigation", () => ({ usePathname: () => window.location.pathname }));

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const user: components["schemas"]["CurrentUserDto"] = {
  id: "0193e0a0-0000-7000-8000-000000000001",
  name: "Ana Exemplo",
  email: "ana@exemplo.com",
  phone: "+5511912345678",
  agency_creation_enabled: false,
  departures_enabled: false,
  properties_enabled: false,
  can_register_properties: false,
  developments_enabled: false,
  development_units_enabled: false,
  rental_months_enabled: false,
  rental_fees_enabled: false,
  contract_templates_enabled: false,
  workspace: { id: "0193e0a0-0000-7000-8000-000000000002", role: "owner", permissions: [] },
};
const fail = (status: number) => HttpResponse.json({ error: { code: "error", message: "Erro" } }, { status });
const me = (respond: () => Response | Promise<Response>) => http.get("*/api/me", respond);

function renderGuard(children: React.ReactNode = <p>Página protegida</p>) {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  const { unmount } = render(
    <QueryClientProvider client={client}>
      <SessionGuard>{children}</SessionGuard>
    </QueryClientProvider>,
  );
  return Object.assign(client, { leave: unmount });
}

beforeEach(() => window.history.replaceState(null, "", "/configuracoes/auditoria?pagina=2"));
afterEach(() => vi.mocked(replaceDocument).mockReset());

describe("SessionGuard", () => {
  it("shows the page only after the person is known", async () => {
    server.use(me(async () => {
      await delay(300);
      return HttpResponse.json({ data: user });
    }));
    renderGuard();
    expect(screen.queryByText("Página protegida")).not.toBeInTheDocument();
    expect((await screen.findByText("Carregando…")).closest("[aria-busy]")).toHaveAttribute("aria-busy", "true");
    expect(await screen.findByText("Página protegida")).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("sends a signed-out person to /entrar and keeps the page they wanted", async () => {
    server.use(me(() => fail(401)));
    renderGuard();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith("/entrar?voltar=%2Fconfiguracoes%2Fauditoria%3Fpagina%3D2"),
    );
    expect(screen.queryByText("Página protegida")).not.toBeInTheDocument();
  });

  it("hides the page and says the session ended when another request gets a 401", async () => {
    let ended = false;
    server.use(
      me(() => (ended ? fail(401) : HttpResponse.json({ data: user }))),
      http.get("*/api/subscription", () => {
        ended = true;
        return fail(401);
      }),
    );
    function Subscription() {
      useQuery({
        queryKey: ["subscription"],
        queryFn: async () => {
          const { data, error, response } = await api.GET("/api/subscription");
          if (!data) throw new ApiError(response, error);
          return data;
        },
      });
      return <p>Página protegida</p>;
    }
    renderGuard(<Subscription />);
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith(
        "/entrar?aviso=sessao-encerrada&voltar=%2Fconfiguracoes%2Fauditoria%3Fpagina%3D2",
      ),
    );
    expect(replaceDocument).toHaveBeenCalledOnce();
    expect(screen.queryByText("Página protegida")).not.toBeInTheDocument();
  });

  it.each([
    [200, "/convite"],
    [404, "/criar-conta"],
    [409, "/"],
  ])("without a workspace, GET /opened-invitation %i leads to %s", async (status, path) => {
    server.use(
      me(() => HttpResponse.json({ data: { ...user, workspace: null } })),
      http.get("*/api/opened-invitation", () => HttpResponse.json(status === 200 ? { data: { kind: "member" } } : {}, { status })),
    );
    renderGuard();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith(path));
    expect(screen.queryByText("Página protegida")).not.toBeInTheDocument();
  });

  it.each([204, 500])("an invitation only to create an account is forgotten and leads there, also when forgetting answers %i", async (status) => {
    const forget = vi.fn(() => new HttpResponse(null, { status }));
    server.use(
      me(() => HttpResponse.json({ data: { ...user, workspace: null } })),
      http.get("*/api/opened-invitation", () => HttpResponse.json({ data: { kind: "own_account" } })),
      http.delete("*/api/opened-invitation", forget),
    );
    renderGuard();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/criar-conta?convite=conta"));
    expect(forget).toHaveBeenCalledOnce();
  });

  it("sends who has to accept new terms to them, and never to create an account", async () => {
    const pending_terms = { version: "1.0", effective_on: "2027-01-15", outdated: true };
    const asked = vi.fn();
    server.use(
      me(() => HttpResponse.json({ data: { ...user, workspace: null, pending_terms } })),
      http.get("*/api/opened-invitation", () => {
        asked();
        return fail(404);
      }),
    );
    renderGuard();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith("/novos-termos?voltar=%2Fconfiguracoes%2Fauditoria%3Fpagina%3D2"),
    );
    expect(screen.queryByText("Página protegida")).not.toBeInTheDocument();
    expect(asked).not.toHaveBeenCalled();
  });

  it.each(["/configuracoes/seguranca", "/novos-termos"])("with new terms to accept, %s opens", async (route) => {
    window.history.replaceState(null, "", route);
    const pending_terms = { version: "1.0", effective_on: "2027-01-15", outdated: true };
    server.use(me(() => HttpResponse.json({ data: { ...user, workspace: null, pending_terms } })));
    renderGuard();
    expect(await screen.findByText("Página protegida")).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("keeps what was typed in Segurança when another tab accepts the terms", async () => {
    window.history.replaceState(null, "", "/configuracoes/seguranca");
    const pending_terms = { version: "1.0", effective_on: "2027-01-15", outdated: true };
    let current: object = { ...user, workspace: null, pending_terms };
    server.use(me(() => HttpResponse.json({ data: current })));
    const client = createQueryClient();
    render(
      <QueryClientProvider client={client}>
        <AppShell>
          <SessionGuard>
            <input aria-label="Senha atual" />
          </SessionGuard>
        </AppShell>
      </QueryClientProvider>,
    );
    await userEvent.type(await screen.findByLabelText("Senha atual"), "digitada");
    current = user;
    await client.refetchQueries({ queryKey: currentUserKey });
    await waitFor(() => expect(client.getQueryData(currentUserKey)).toEqual(user));
    expect((await screen.findAllByRole("navigation", { name: "Principal" }))[0]).toBeInTheDocument();
    expect(screen.getByLabelText("Senha atual")).toHaveValue("digitada");
  });

  const routes = readdirSync("app/(app)", { recursive: true, encoding: "utf8" })
    .filter((file) => /(^|\/)page\.tsx$/.test(file))
    .map((file) => `/${file.replace(/\/?page\.tsx$/, "")}`);

  it("opens only the security pages to who has no active account", async () => {
    const workspaces = [{ id: "0193e0a0-0000-7000-8000-000000000003", name: "Conta Exemplo", kind: "individual" as const, role: "owner" as const }];
    const security = ["/configuracoes/seguranca", "/configuracoes/seguranca/atividade", "/configuracoes/seguranca/regras-aceitas", "/configuracoes/seguranca/saidas", "/configuracoes/seguranca/saidas/[id]"];
    const open: string[] = [];
    for (const accounts of [[], workspaces]) {
      server.use(
        me(() => HttpResponse.json({ data: { ...user, workspace: null, workspaces: accounts } })),
        http.get("*/api/opened-invitation", () => fail(404)),
      );
      for (const route of [...routes, "/configuracoes/segurancax"].sort()) {
        vi.mocked(replaceDocument).mockClear();
        window.history.replaceState(null, "", route);
        const page = renderGuard();
        await waitFor(() => {
          const shown = screen.queryByText("Página protegida");
          const closed = accounts.length
            ? screen.queryByRole("heading", { name: "Escolha uma conta" })
            : vi.mocked(replaceDocument).mock.calls.length > 0;
          expect(Boolean(shown) !== Boolean(closed)).toBe(true);
        });
        if (screen.queryByText("Página protegida")) open.push(route);
        page.leave();
      }
    }
    expect(routes.length).toBeGreaterThan(20);
    expect(open).toEqual([...security, ...security]);
  });

  it("sends who has no session to /entrar from the security page, to come back to it", async () => {
    window.history.replaceState(null, "", "/configuracoes/seguranca?pagina=2");
    server.use(me(() => fail(401)));
    renderGuard();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith("/entrar?voltar=%2Fconfiguracoes%2Fseguranca%3Fpagina%3D2"),
    );
    expect(screen.queryByText("Página protegida")).not.toBeInTheDocument();
  });

  it("offers a retry instead of losing the invitation when that request fails", async () => {
    let calls = 0;
    server.use(
      me(() => HttpResponse.json({ data: { ...user, workspace: null } })),
      http.get("*/api/opened-invitation", () => (++calls === 1 ? fail(500) : HttpResponse.json({ data: { kind: "member" } }))),
    );
    renderGuard();
    await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/convite"));
  });

  it("keeps the person here when the API is down, and keeps focus on the page through the retries", async () => {
    let calls = 0;
    server.use(me(async () => {
      await delay(50);
      return ++calls < 3 ? fail(500) : HttpResponse.json({ data: user });
    }));
    renderGuard();
    await screen.findByRole("alert");
    await new Promise((resolve) => setTimeout(resolve));
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    await waitFor(() => expect(calls).toBe(2));
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Algo deu errado" })).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByText("Página protegida")).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("keeps the page when only a later check fails", async () => {
    let calls = 0;
    server.use(me(() => (++calls === 1 ? HttpResponse.json({ data: user }) : fail(500))));
    const client = renderGuard();
    await screen.findByText("Página protegida");
    await client.refetchQueries({ queryKey: currentUserKey });
    expect(calls).toBe(2);
    expect(screen.getByText("Página protegida")).toBeInTheDocument();
  });
});
