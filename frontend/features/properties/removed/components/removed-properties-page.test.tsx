import { onlineManager } from "@tanstack/react-query";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import type { RemovedProperty } from "../../shared/api/use-removed";
import { flat, list, refuse, renderSignedIn } from "../../shared/test-support";
import { RemovedPropertiesPage } from "./removed-properties-page";

const { back, push } = vi.hoisted(() => ({ back: vi.fn(), push: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ back, push }) }));

let removed: RemovedProperty[];
let restored: string[];

const property = (index: number, more: Partial<RemovedProperty> = {}): RemovedProperty => ({
  id: `imovel-${index}`,
  code: `IM-000${index}`,
  title: `Casa ${index}`,
  district: "Centro",
  city: "Goiânia",
  // Still the day before in São Paulo.
  removed_at: "2026-12-21T02:00:00Z",
  removed_by: { name: "Ana Exemplo" },
  ...more,
});

const open = (searchParams = "") =>
  renderSignedIn(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      <RemovedPropertiesPage />
      <Toaster />
    </NuqsTestingAdapter>,
  );

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  back.mockReset();
  push.mockReset();
  removed = [property(1), property(2, { removed_by: null })];
  restored = [];
  server.use(
    http.get("*/api/properties/removed", () => list(removed)),
    http.post("*/api/properties/:id/restoration", ({ params }) => {
      restored.push(String(params.id));
      removed = removed.filter(({ id }) => id !== params.id);
      return HttpResponse.json({ data: flat });
    }),
  );
});

it("says what was removed, when and by whom, and links to nothing", async () => {
  open();
  const rows = await screen.findAllByRole("listitem");
  expect(rows[0]).toHaveTextContent("Casa 1IM-0001 · Centro, GoiâniaRemovido em 20/12/2026 por Ana Exemplo");
  expect(rows[1]).toHaveTextContent("por pessoa que saiu da conta");
  expect(screen.getAllByRole("link").map((link) => link.textContent)).toEqual(["Imóveis"]);
});

it("restores without asking, goes to the next row and then to the title", async () => {
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Restaurar IM-0001" }));
  await userEvent.click(await screen.findByRole("button", { name: "Abrir" }));
  expect(push).toHaveBeenCalledExactlyOnceWith("/imoveis/imovel-1");
  await waitFor(() => expect(screen.getAllByRole("listitem").filter((row) => row.textContent?.startsWith("Casa"))).toHaveLength(1));
  await userEvent.click(screen.getByRole("button", { name: "Restaurar IM-0002" }));
  expect(await screen.findByText("Nenhum imóvel removido")).toBeInTheDocument();
  expect(screen.getByText("Se você remover um imóvel, ele aparece aqui.")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  expect(restored).toEqual(["imovel-1", "imovel-2"]);
});

it.each([
  ["it may have been restored", () => HttpResponse.error() as Response, "Não deu para confirmar se o imóvel foi restaurado. Verifique sua conexão e confira em Imóveis antes de repetir."],
  ["it was restored", () => HttpResponse.json({ data: flat }) as Response, "Imóvel restaurado."],
])("says that %s without waiting for the network to come back", async (_, reply, said) => {
  server.use(http.post("*/api/properties/:id/restoration", reply));
  const { client } = open();
  const button = await screen.findByRole("button", { name: "Restaurar IM-0001" });
  loseNetworkIn(client, "*/api/properties/removed");
  await userEvent.click(button);
  expect(await screen.findByText(said)).toBeInTheDocument();
  expect(onlineManager.isOnline()).toBe(false);
});

it("does not say that it was restored after a lost answer, even when it left the list", async () => {
  server.use(
    http.post("*/api/properties/:id/restoration", () => {
      removed = removed.slice(1);
      return refuse(500);
    }),
  );
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Restaurar IM-0001" }));
  expect(await screen.findByText("Não deu para confirmar se o imóvel foi restaurado. Confira em Imóveis antes de repetir.")).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByText("Casa 1")).not.toBeInTheDocument());
  expect(screen.queryByText("Imóvel restaurado.")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Fechar" })).toBeInTheDocument();
});

it("lands on the next row", async () => {
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Restaurar IM-0001" }));
  await waitFor(() => expect(document.activeElement).toHaveTextContent(/^Casa 2/));
});

it("goes to the last page that exists when the one it is on gets empty", async () => {
  removed = Array.from({ length: 21 }, (_, index) => property(index + 10));
  server.use(
    http.get("*/api/properties/removed", ({ request }) => {
      const page = Number(new URL(request.url).searchParams.get("page"));
      return list(removed.slice((page - 1) * 20, page * 20), removed.length, page);
    }),
  );
  open("?pagina=2");
  await userEvent.click(await screen.findByRole("button", { name: "Restaurar IM-00030" }));
  expect(await screen.findByText("Casa 10")).toBeInTheDocument();
  expect(screen.queryByText("Esta página não existe")).not.toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
});

it("goes back to the list as it was", async () => {
  const entries = () => [{ url: "http://localhost/imoveis?situacao=vendido" }, { url: "http://localhost/imoveis/removidos" }];
  vi.stubGlobal("navigation", { currentEntry: { index: 1 }, entries });
  open();
  await userEvent.click(screen.getByRole("link", { name: "Imóveis" }));
  expect(back).toHaveBeenCalledOnce();
  vi.unstubAllGlobals();
});

it("shows the current list when somebody else restored it first", async () => {
  server.use(
    http.post("*/api/properties/:id/restoration", () => {
      removed = removed.slice(1);
      return refuse(404);
    }),
  );
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Restaurar IM-0001" }));
  expect(await screen.findByText("Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
  expect(screen.queryByText("Casa 1")).not.toBeInTheDocument();
});

it("offers to try again when it fails", async () => {
  server.use(http.get("*/api/properties/removed", () => refuse(400)));
  open();
  expect(await screen.findByText("Não foi possível carregar os imóveis removidos.")).toBeInTheDocument();
  server.use(http.get("*/api/properties/removed", () => list(removed)));
  await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
  expect(within(await screen.findByRole("list")).getByText("Casa 1")).toBeInTheDocument();
});

it("names only the city of a property whose owner was anonymized", async () => {
  removed = [property(1, { district: "" })];
  open();
  expect(await screen.findByText(/· Goiânia$/)).toBeInTheDocument();
});
