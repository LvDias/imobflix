import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";

const ana = { id: "ana", name: "Ana Exemplo", workspace: { id: "conta-ana", role: "owner", permissions: [] } };
const bia = { id: "bia", name: "Bia Exemplo", workspace: { id: "conta-bia", role: "owner", permissions: [] } };
const replaceDocument = vi.fn();

let current: typeof ana | null;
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
    return <p>{useCurrentUser().data?.name ?? "Sem sessão"}</p>;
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

const announce = () => {
  const otherTab = new BroadcastChannel("session");
  otherTab.postMessage("changed");
  setTimeout(() => otherTab.close(), 100);
};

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
