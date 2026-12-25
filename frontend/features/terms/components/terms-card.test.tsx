import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { legalVersions } from "@/lib/legal";
import { server } from "@/test/server";
import { TermsCard } from "./terms-card";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

let reads: number;
let fails: boolean;

beforeEach(() => {
  reads = 0;
  fails = false;
  legalVersions.splice(
    0,
    Infinity,
    { number: "1.0", effectiveOn: "2027-01-15", changes: ["Mudança"] },
    { number: "0.1", effectiveOn: "2026-12-21", changes: [] },
  );
});

function open(news: Record<string, unknown> = {}) {
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspace: null, ...news } })),
    http.get("*/api/me/terms-acceptances", () => {
      reads++;
      if (fails) return new HttpResponse(null, { status: 500 });
      return HttpResponse.json({
        data: [
          { version: "1.0", accepted_at: "2027-01-16T01:30:00Z" },
          { version: "0.1", accepted_at: "2026-12-21T15:00:00Z" },
        ],
        meta: { page: 1, per_page: 100, total: 2 },
      });
    }),
  );
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  render(
    <QueryClientProvider client={client}>
      <TermsCard />
    </QueryClientProvider>,
  );
  return client;
}

it("says the last version accepted, and lists them with day and time", async () => {
  open();
  expect(await screen.findByText("Você aceitou a versão 1.0 em 15/01/2027.")).toBeVisible();
  expect(screen.queryByText("Uma versão nova espera o seu aceite.")).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Ver meus aceites" }));
  const rows = within(await screen.findByRole("dialog", { name: "Meus aceites" })).getAllByRole("listitem");
  expect(rows).toHaveLength(2);
  expect(rows[0]).toHaveTextContent("Aceita em 15/01/2027 22:30");
  expect(rows.map((row) => within(row).getAllByRole("link").map((link) => link.getAttribute("href")))).toEqual([
    ["/termos/1.0", "/privacidade/1.0"],
    ["/termos/0.1", "/privacidade/0.1"],
  ]);
});

it("takes who has a version to accept to it, and back here", async () => {
  open({ pending_terms: { version: "1.1", effective_on: "2027-02-01", outdated: true } });
  expect(await screen.findByText("Uma versão nova espera o seu aceite.")).toBeVisible();
  expect(screen.getByRole("link", { name: "Ver o que mudou" })).toHaveAttribute(
    "href",
    "/novos-termos?voltar=%2Fconfiguracoes%2Fseguranca",
  );
});

it("offers to try again when the acceptances cannot be read", async () => {
  fails = true;
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
  expect(screen.getByRole("heading", { name: "Termos e privacidade" })).toHaveFocus();
  await waitFor(() => expect(reads).toBe(2));
});

it("has only the links of the texts while there is a single version, and reads nothing", async () => {
  legalVersions.splice(0, 1);
  const client = open();
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(screen.getAllByRole("link").map((link) => [link.textContent, link.getAttribute("href")])).toEqual([
    ["Termos de uso (abre em nova aba)", "/termos"],
    ["Política de privacidade (abre em nova aba)", "/privacidade"],
  ]);
  expect(screen.queryByText("Carregando os seus aceites…")).not.toBeInTheDocument();
  expect(reads).toBe(0);
});
