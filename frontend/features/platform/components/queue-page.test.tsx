import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { businessDate } from "@/components/shared/business-date";
import { server } from "@/test/server";
import type { CheckRow } from "../api/use-checks";
import { QueuePage } from "./queue-page";
import { ana, fail, notOfTheTeam, opensArea, press, renderArea, rowOf, signedIn } from "./test-support";

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }), usePathname: () => "/equipe/creci" }));
vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const bia = rowOf({ user_id: "0193e0a0-0000-7000-8000-0000000000b1", full_name: "Bia Exemplo" });
let lists: Record<string, CheckRow[]>;
let total: number | undefined;

const link = (name: string | RegExp) => screen.findByRole("link", { name });

beforeEach(() => {
  push.mockReset();
  lists = { waiting: [rowOf(), bia], due: [] };
  total = undefined;
  server.use(
    opensArea(),
    signedIn(),
    http.get("*/api/platform/creci-checks", ({ request }) => {
      const params = new URL(request.url).searchParams;
      const rows = lists[params.get("list") ?? ""] ?? [];
      const page = Number(params.get("page"));
      return HttpResponse.json({
        data: page === 1 ? rows : [],
        counts: { waiting: lists.waiting?.length, due: lists.due?.length },
        meta: { page, per_page: 20, total: total ?? rows.length },
      });
    }),
  );
});

it("lists who waits, and opens a case after renewing the session", async () => {
  renderArea(<QueuePage />);
  const row = await link(/^Ana Exemplo CRECI-GO 00000 · .* Pediu em 26\/12\/2026/);
  expect(row).toHaveTextContent("CRECI-GO 00000 · Pessoa física");
  expect(row).toHaveTextContent(/Pediu em 26\/12\/2026 14:05 · (hoje|há \d+ dias?)/);
  expect(await link("Para conferir (2)")).toHaveAttribute("aria-current", "page");
  expect(await link("Conferir de novo (0)")).not.toHaveAttribute("aria-current");
  await userEvent.click(row);
  await waitFor(() => expect(push).toHaveBeenCalledWith(`/equipe/creci/${ana.user_id}`));
});

it("does not open the own one", async () => {
  lists.waiting = [rowOf({ is_own: true })];
  renderArea(<QueuePage />);
  expect(await screen.findByText("É o seu CRECI. Outra pessoa da equipe precisa conferir.")).toBeVisible();
  expect(screen.queryByRole("link", { name: /Ana Exemplo/ })).not.toBeInTheDocument();
});

it("says how late a check is", async () => {
  lists.due = [rowOf({ state: "checked", decided_at: "2026-06-29T15:00:00Z", check_again_on: businessDate(-5) })];
  renderArea(<QueuePage />, { search: "?lista=de-novo" });
  const row = await link(/^Ana Exemplo .* Atrasada há 5 dias$/);
  expect(row).toHaveTextContent("Conferido em 29/06/2026");
  expect(within(row).getByText("Atrasada há 5 dias")).toBeVisible();
});

it("says that nothing waits, in each list", async () => {
  lists.waiting = [];
  renderArea(<QueuePage />);
  expect(await screen.findByText("Nenhum pedido na fila")).toBeVisible();
  await userEvent.click(await link("Conferir de novo (0)"));
  expect(await screen.findByText("Nada para conferir de novo hoje")).toBeVisible();
  expect(screen.getByRole("heading", { level: 2, name: "Conferir de novo" })).toHaveFocus();
});

it("goes back from a page past the end", async () => {
  total = 21;
  renderArea(<QueuePage />, { search: "?pagina=9" });
  expect(await screen.findByText("Esta página não existe")).toBeVisible();
  await press("Ir para a primeira página");
  expect(await link(/^Ana Exemplo/)).toBeVisible();
  expect(screen.getByText("Página 1 de 2 · 21 registros")).toBeVisible();
});

it("offers to try again when the list does not come", async () => {
  server.use(http.get("*/api/platform/creci-checks", () => fail(500), { once: true }));
  renderArea(<QueuePage />);
  expect(await screen.findByText("Não foi possível carregar os pedidos.")).toBeVisible();
  await press("Tentar novamente");
  expect(await link(/^Ana Exemplo/)).toBeVisible();
});

const found = (answer: (params: URLSearchParams) => Response) =>
  http.get("*/api/platform/creci-checks/search", ({ request }) => answer(new URL(request.url).searchParams));

async function search(number: string) {
  await userEvent.selectOptions(await screen.findByLabelText("Estado (UF)"), "GO");
  await userEvent.type(screen.getByLabelText("Número do CRECI"), number);
  await press("Buscar");
}

it("searches a number that never goes to the address", async () => {
  let asked = "";
  const addresses: string[] = [];
  server.use(
    found((params) => {
      asked = params.toString();
      return HttpResponse.json({ data: [rowOf({ state: "suspended", decided_at: "2026-12-20T15:00:00Z" })] });
    }),
  );
  renderArea(<QueuePage />, { onAddress: (query) => addresses.push(query) });
  await userEvent.click(await link("Buscar uma inscrição"));
  await search("98.765-F");
  expect(await link(/^Ana Exemplo CRECI-GO 00000 · .* Suspenso em 20\/12\/2026$/)).toBeVisible();
  expect(screen.getByText("1 inscrição")).toBeInTheDocument();
  expect(asked).toBe("state=GO&number=98.765-F");
  expect(addresses).toEqual(["?lista=buscar"]);
  expect(window.location.href).not.toContain("98");
});

it("asks for both fields, and says when nobody has the number or there were too many searches", async () => {
  renderArea(<QueuePage />, { search: "?lista=buscar" });
  await press("Buscar");
  await waitFor(() => expect(screen.getByLabelText("Número do CRECI")).toHaveAccessibleDescription("Preencha este campo."));
  server.use(found(() => HttpResponse.json({ data: [] })));
  await search("1");
  expect(await screen.findByText("Nenhuma inscrição decidida com este número neste estado.")).toBeVisible();
  server.use(found(() => fail(429, "rate_limited", null, "Erro", 60)));
  await press("Buscar");
  expect(await screen.findByText("Muitas buscas. Tente de novo em 1 minuto.")).toBeVisible();
});

it("leaves the area when the person is taken out of the team", async () => {
  renderArea(<QueuePage />);
  await link(/^Ana Exemplo/);
  server.use(
    http.get("*/api/platform/creci-checks", notOfTheTeam),
    http.get("*/api/platform/entry", notOfTheTeam),
  );
  await userEvent.click(await link("Conferir de novo (0)"));
  expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
  expect(document.body).not.toHaveTextContent("Ana Exemplo");
});
