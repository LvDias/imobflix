import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";

const ana = { id: "ana", name: "Ana Exemplo", workspace: { id: "conta-ana", role: "owner", permissions: [] } };
const bia = { id: "bia", name: "Bia Exemplo", workspace: { id: "conta-bia", role: "owner", permissions: [] } };
const replaceDocument = vi.fn();

let current: (Omit<typeof ana, "workspace"> & { workspace: typeof ana.workspace | null }) | null;
let writes: number;

beforeEach(() => {
  vi.resetModules();
  replaceDocument.mockReset();
  current = ana;
  writes = 0;
  server.use(
    http.get("*/api/me", () => (current ? HttpResponse.json({ data: current }) : new HttpResponse(null, { status: 401 }))),
    http.delete("*/api/sessions", () => {
      writes++;
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

async function openPage() {
  vi.doMock("@/lib/session", async (original) => ({
    ...(await original<typeof import("@/lib/session")>()),
    replaceDocument,
  }));
  const { useCurrentUser } = await import("@/lib/session");
  const { PersonWatch } = await import("./person-watch");
  const { api } = await import("@/lib/api/client");
  function Page() {
    return (
      <>
        <p>{useCurrentUser().data?.name ?? "Sem sessão"}</p>
        <main>
          <form>
            <input aria-label="Senha atual" />
          </form>
        </main>
      </>
    );
  }
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <PersonWatch>
        <Page />
      </PersonWatch>
    </QueryClientProvider>,
  );
  return { api, client };
}

const announce = (message = "changed") => {
  const otherTab = new BroadcastChannel("session");
  otherTab.postMessage(message);
  setTimeout(() => otherTab.close(), 100);
};
const field = () => screen.queryByLabelText("Senha atual");

async function expectDropped() {
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
  expect(screen.queryByText("Ana Exemplo")).not.toBeInTheDocument();
}

it("drops the page at once when another tab signs in or out", async () => {
  await openPage();
  await screen.findByText("Ana Exemplo");
  announce();
  await expectDropped();
});

it("leaves a page with nobody signed in alone", async () => {
  current = null;
  await openPage();
  await screen.findByText("Sem sessão");
  announce();
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(replaceDocument).not.toHaveBeenCalled();
});

it("drops the page when a later check finds another person", async () => {
  const { client } = await openPage();
  await screen.findByText("Ana Exemplo");
  current = bia;
  await client.refetchQueries();
  await expectDropped();
});

it("never sends a write as another person", async () => {
  const { api } = await openPage();
  await screen.findByText("Ana Exemplo");
  current = bia;
  await expect(api.DELETE("/api/sessions")).rejects.toThrow();
  expect(writes).toBe(0);
  await expectDropped();
});

it("checks the person again after a refresh, before repeating the write", async () => {
  const { api } = await openPage();
  await screen.findByText("Ana Exemplo");
  current = null;
  server.use(
    http.post("*/api/sessions/refresh", () => {
      current = bia;
      return new HttpResponse(null, { status: 204 });
    }),
  );
  await expect(api.DELETE("/api/sessions")).rejects.toThrow();
  expect(writes).toBe(0);
});

it("sends the write when the person is the same", async () => {
  const { api } = await openPage();
  await screen.findByText("Ana Exemplo");
  expect((await api.DELETE("/api/sessions")).response.status).toBe(204);
  expect(writes).toBe(1);
  expect(replaceDocument).not.toHaveBeenCalled();
});

it("tells the other tabs about a sign-up only when it signs the person in", async () => {
  const { api } = await openPage();
  const heard = vi.fn();
  const otherTab = new BroadcastChannel("session");
  otherTab.onmessage = heard;
  let completed = false;
  const answer = () => HttpResponse.json({ data: { completed } });
  server.use(
    http.post("*/api/sign-ups/current/email/codes", answer),
    http.post("*/api/sign-ups/current/email/confirm", answer),
  );
  const confirm = () =>
    api.POST("/api/sign-ups/current/{channel}/confirm", {
      params: { path: { channel: "email" } },
      body: { code: "123456" },
    });
  await api.POST("/api/sign-ups/current/{channel}/codes", { params: { path: { channel: "email" } } });
  await confirm();
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(heard).not.toHaveBeenCalled();

  completed = true;
  expect((await confirm()).data?.data.completed).toBe(true);
  await waitFor(() => expect(heard).toHaveBeenCalledOnce());
  otherTab.close();
});

it("tells the other tabs only when the session really changed", async () => {
  const { api } = await openPage();
  const heard = vi.fn();
  const otherTab = new BroadcastChannel("session");
  otherTab.onmessage = heard;
  server.use(http.post("*/api/sign-out", () => new HttpResponse(null, { status: 500 })));
  await api.POST("/api/sign-out");
  server.use(http.post("*/api/sign-out", () => new HttpResponse(null, { status: 204 })));
  await api.POST("/api/sign-out");
  await waitFor(() => expect(heard).toHaveBeenCalled());
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(heard).toHaveBeenCalledOnce();
  otherTab.close();
});

it.each(["read", "write"] as const)(
  "without an active account, a %s after the session ended elsewhere drops the page and comes back to it",
  async (kind) => {
    window.history.replaceState(null, "", "/configuracoes/seguranca?pagina=2");
    current = { ...ana, workspace: null };
    server.use(
      http.get("*/api/sessions", () => new HttpResponse(null, { status: 401 })),
      http.post("*/api/sessions/refresh", () => new HttpResponse(null, { status: 401 })),
    );
    const { api } = await openPage();
    await screen.findByText("Ana Exemplo");
    current = null;
    await (kind === "read" ? api.GET("/api/sessions") : api.DELETE("/api/sessions")).catch(() => {});
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith(
        "/entrar?aviso=sessao-encerrada&voltar=%2Fconfiguracoes%2Fseguranca%3Fpagina%3D2",
      ),
    );
    expect(field()).not.toBeInTheDocument();
    expect(writes).toBe(0);
  },
);

it("says that what was typed was not saved when the session ended elsewhere", async () => {
  window.history.replaceState(null, "", "/clientes");
  server.use(http.post("*/api/sessions/refresh", () => new HttpResponse(null, { status: 401 })));
  const { api } = await openPage();
  await screen.findByText("Ana Exemplo");
  await userEvent.type(field()!, "texto digitado");
  current = null;
  await api.DELETE("/api/sessions").catch(() => {});
  await waitFor(() =>
    expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/entrar?aviso=sessao-encerrada&voltar=%2Fclientes", {
      warning: "O que você digitou não foi salvo.",
    }),
  );
});

it.each([true, false])(
  "without an active account, another tab that opens one drops what was typed and sends nothing (heard: %s)",
  async (heard) => {
    current = { ...ana, workspace: null };
    const { api } = await openPage();
    await screen.findByText("Ana Exemplo");
    await userEvent.type(field()!, "senha digitada");
    current = ana;
    if (heard) announce("account");
    else await expect(api.DELETE("/api/sessions")).rejects.toThrow();
    await expectDropped();
    expect(field()).not.toBeInTheDocument();
    expect(writes).toBe(0);
  },
);

const asking = (active_workspace_id: string | null) =>
  ({
    ...ana,
    workspace: null,
    pending_terms: {
      version: "1.0",
      effective_on: "2027-01-15",
      outdated: true,
      active_workspace_id,
      owns_an_account: true,
    },
  }) as typeof current;

it("keeps the page of the same account when new terms have to be accepted", async () => {
  const { client } = await openPage();
  await screen.findByText("Ana Exemplo");
  await userEvent.type(field()!, "texto digitado");
  current = asking("conta-ana");
  await client.refetchQueries();
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(field()).toHaveValue("texto digitado");
  expect(replaceDocument).not.toHaveBeenCalled();
});

it.each([null, "conta-bia"])(
  "drops the page, and says that what was typed was lost, when new terms wait and the active account is %s",
  async (active) => {
    const { client } = await openPage();
    await screen.findByText("Ana Exemplo");
    await userEvent.type(field()!, "texto digitado");
    current = asking(active);
    await client.refetchQueries();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", { warning: "O que você digitou não foi salvo." }));
    expect(screen.queryByText("Ana Exemplo")).not.toBeInTheDocument();
    expect(field()).not.toBeInTheDocument();
  },
);

it("drops the stopped copy too when its account is lost while new terms wait", async () => {
  const workspaces = [ana, bia].map(({ workspace }) => ({ id: workspace.id, name: `Conta ${workspace.id}` }));
  current = { ...ana, workspaces } as typeof current;
  const { client } = await openPage();
  await screen.findByText("Ana Exemplo");
  current = { ...ana, workspace: bia.workspace, workspaces } as typeof current;
  await client.refetchQueries();
  expect(await screen.findByText(/A conta ativa mudou em outra aba/)).toBeInTheDocument();
  expect(field()).toBeInTheDocument();
  current = asking(null);
  window.dispatchEvent(new Event("focus"));
  await expectDropped();
  expect(field()).not.toBeInTheDocument();
});

it("keeps a page opened with the terms waiting when another tab accepts them", async () => {
  current = asking("conta-ana");
  const { client } = await openPage();
  await screen.findByText("Ana Exemplo");
  await userEvent.type(field()!, "texto digitado");
  current = ana;
  await client.refetchQueries();
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(field()).toHaveValue("texto digitado");
  expect(replaceDocument).not.toHaveBeenCalled();
});

it("reads the person again when the terms refuse a write of who has no account", async () => {
  current = { ...ana, workspace: null };
  const { api, client } = await openPage();
  await screen.findByText("Ana Exemplo");
  server.use(
    http.delete("*/api/sessions", () => {
      current = asking(null);
      return HttpResponse.json({ error: { code: "terms_outdated", message: "Erro", field: null } }, { status: 403 });
    }),
  );
  expect((await api.DELETE("/api/sessions")).response.status).toBe(403);
  await waitFor(() =>
    expect(client.getQueryData(["current-user"])).toMatchObject({ pending_terms: { outdated: true } }),
  );
  expect(replaceDocument).not.toHaveBeenCalled();
});

it("changes the password for the active account on a page opened when the terms were already required", async () => {
  const changed = vi.fn();
  server.use(
    http.put("*/api/password", ({ request }) => {
      changed(request.headers.get("X-Workspace-Id"));
      return new HttpResponse(null, { status: 204 });
    }),
  );
  current = asking("conta-ana");
  const { api } = await openPage();
  await screen.findByText("Ana Exemplo");
  await api.PUT("/api/password", { body: {} as never });
  expect(changed).toHaveBeenCalledExactlyOnceWith("conta-ana");
  expect(replaceDocument).not.toHaveBeenCalled();
});

const withAccount = (is_suspended: boolean) =>
  ({ ...ana, workspaces: [{ id: "conta-ana", name: "Conta Ana", is_suspended }] }) as typeof current;
const accountSuspended = () =>
  HttpResponse.json({ error: { code: "account_suspended", message: "Erro", field: null } }, { status: 403 });

it.each([
  ["", undefined],
  ["texto digitado", { warning: "O que você digitou não foi salvo." }],
])("opens the same address again when the account is suspended with %j typed", async (typed, notice) => {
  window.history.replaceState(null, "", "/clientes?pagina=2");
  current = withAccount(false);
  const { api } = await openPage();
  await screen.findByText("Ana Exemplo");
  if (typed) await userEvent.type(field()!, typed);
  current = withAccount(true);
  server.use(http.get("*/api/contacts", accountSuspended));
  await expect(api.GET("/api/contacts")).rejects.toThrow();
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/clientes?pagina=2", ...(notice ? [notice] : [])));
  expect(screen.queryByText("Ana Exemplo")).not.toBeInTheDocument();
  expect(field()).not.toBeInTheDocument();
  window.history.replaceState(null, "", "/");
});

it.each([
  ["/clientes?novo=1", "/clientes"],
  ["/clientes?busca=ana+exemplo&novo=1&pagina=2", "/clientes?busca=ana+exemplo&pagina=2"],
])("suspended at %s, opens %s: the sheet does not come back empty when the suspension ends", async (address, opened) => {
  window.history.replaceState(null, "", address);
  current = withAccount(false);
  const { api } = await openPage();
  await screen.findByText("Ana Exemplo");
  current = withAccount(true);
  server.use(http.get("*/api/contacts", accountSuspended));
  await expect(api.GET("/api/contacts")).rejects.toThrow();
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(opened));
  window.history.replaceState(null, "", "/");
});

it("finds the suspension when the person comes back to the tab", async () => {
  current = withAccount(false);
  await openPage();
  await screen.findByText("Ana Exemplo");
  current = withAccount(true);
  window.dispatchEvent(new Event("focus"));
  await expectDropped();
});

it("does not open again and again an account that was suspended already, and gives it back when it opens", async () => {
  current = withAccount(true);
  const { api, client } = await openPage();
  await screen.findByText("Ana Exemplo");
  expect(client.getQueryData(["current-user"])).toMatchObject({ workspace: null, suspended: { id: "conta-ana" } });
  server.use(http.get("*/api/contacts", accountSuspended));
  expect((await api.GET("/api/contacts")).response.status).toBe(403);
  current = withAccount(false);
  await client.refetchQueries();
  expect(client.getQueryData(["current-user"])).toMatchObject({ workspace: { id: "conta-ana" } });
  expect(replaceDocument).not.toHaveBeenCalled();
});

it("keeps the page when what is suspended is another account of the person", async () => {
  current = withAccount(false);
  const { api } = await openPage();
  await screen.findByText("Ana Exemplo");
  await userEvent.type(field()!, "texto digitado");
  server.use(http.post("*/api/workspaces", accountSuspended));
  expect((await api.POST("/api/workspaces", { body: {} as never })).response.status).toBe(403);
  expect(field()).toHaveValue("texto digitado");
  expect(replaceDocument).not.toHaveBeenCalled();
});
