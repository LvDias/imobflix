import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import { TermsNotice } from "./terms-notice";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const workspace = { id: "conta-ana", permissions: [] };
let dismissed: unknown[];
let status: number;

beforeEach(() => {
  dismissed = [];
  status = 204;
});

function open(news: Record<string, unknown>) {
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspace, ...news } })),
    http.post("*/api/me/terms-notices", async ({ request }) => {
      dismissed.push(await request.json());
      return new HttpResponse(null, { status });
    }),
  );
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  render(
    <QueryClientProvider client={client}>
      <TermsNotice />
      <h1 tabIndex={-1}>Início</h1>
      <Toaster />
    </QueryClientProvider>,
  );
  return client;
}

it("says when the new version starts, with one way out: reading it", async () => {
  open({ pending_terms: { version: "1.0", effective_on: "2027-01-15", outdated: false } });
  expect(await screen.findByText(/mudam em 15\/01\/2027\./)).toBeVisible();
  expect(screen.getByRole("link", { name: "Ver o que mudou" })).toHaveAttribute("href", "/novos-termos");
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
});

it("dismisses the version that asks for nothing, and keeps the focus on the page", async () => {
  open({ terms_notice: { version: "1.1", effective_on: "2027-06-01" } });
  await userEvent.click(await screen.findByRole("button", { name: "Entendi" }));
  await waitFor(() => expect(screen.queryByText(/Atualizamos os Termos/)).not.toBeInTheDocument());
  expect(dismissed).toEqual([{ version: "1.1" }]);
  expect(screen.getByRole("heading", { name: "Início" })).toHaveFocus();
});

it("keeps the notice when dismissing it fails", async () => {
  status = 500;
  open({ terms_notice: { version: "1.1", effective_on: "2027-06-01" } });
  await userEvent.click(await screen.findByRole("button", { name: "Entendi" }));
  expect(await screen.findByText(/Não deu para confirmar se o aviso foi dispensado\. Toque de novo em Entendi\./)).toBeVisible();
  expect(screen.getByRole("button", { name: "Entendi" })).toBeVisible();
});

it("shows nothing without a new version", async () => {
  const client = open({});
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(screen.queryByRole("link")).not.toBeInTheDocument();
});
