import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { flat, list, refuse, renderSignedIn } from "../../shared/test-support";
import { PropertySearch } from "./property-search";

const sold = { ...flat, id: "vendido", code: "IM-0001", title: "Casa vendida", status: "sold" as const };
const rented = { ...flat, id: "locacao", code: "IM-0002", title: "Sala para alugar", purpose: "rent" as const, sale_price_cents: null };
let asked: (string | null)[];
let onPick: ReturnType<typeof vi.fn<(property: unknown) => void>>;

const label = "Buscar imóvel por título, código ou condomínio";
const search = (text: string) => userEvent.type(screen.getByLabelText(label), text);

beforeEach(() => {
  asked = [];
  onPick = vi.fn<(property: unknown) => void>();
  server.use(
    http.get("*/api/properties", ({ request }) => {
      const params = new URL(request.url).searchParams;
      asked.push(params.get("text"));
      return params.get("status") === "all" ? list([sold, rented, flat]) : list([rented, flat]);
    }),
  );
});

it("shows the ones on the market first, and gives what the deal copies", async () => {
  renderSignedIn(<PropertySearch onPick={onPick} />);
  await search("a");
  await search("p");
  expect(await screen.findByText("3 imóveis encontrados.")).toBeInTheDocument();
  expect(new Set(asked)).toEqual(new Set(["ap"]));
  const rows = within(screen.getByRole("list", { name: "Imóveis encontrados" })).getAllByRole("listitem");
  expect(rows.map((row) => row.textContent)).toEqual([
    expect.stringContaining(rented.title),
    expect.stringContaining(flat.title),
    expect.stringContaining(sold.title),
  ]);
  expect(rows[0]).toHaveTextContent("Só para locação. Ainda não dá para ligar.");
  expect(within(rows[0]!).queryByRole("button")).not.toBeInTheDocument();
  expect(rows[2]).toHaveTextContent("Vendido");
  await userEvent.click(within(rows[1]!).getByRole("button"));
  expect(onPick).toHaveBeenCalledExactlyOnceWith({
    id: flat.id,
    code: flat.code,
    title: flat.title,
    use: "residential",
    type: "Apartamento",
    sale_price_cents: flat.sale_price_cents,
  });
});

it("never sends a CPF in the address", async () => {
  renderSignedIn(<PropertySearch onPick={onPick} />);
  await search("529.982.247-25");
  expect(await screen.findByText("Busque pelo título, pelo código ou pelo condomínio, sem CPF nem CNPJ.")).toBeInTheDocument();
  await new Promise((resolve) => setTimeout(resolve, 400));
  expect(asked.filter((text) => text?.includes("247-25"))).toEqual([]);
});

it("says that there is none, or that it failed", async () => {
  server.use(http.get("*/api/properties", () => list([])));
  renderSignedIn(<PropertySearch onPick={onPick} />);
  await search("ap");
  expect(await screen.findByText("Nenhum imóvel encontrado.")).toBeInTheDocument();
  expect(screen.getByRole("link", { name: /^Cadastrar imóvel/  })).toHaveAttribute("href", "/imoveis?novo=1");
  server.use(http.get("*/api/properties", () => refuse(500)));
  await search("x");
  await waitFor(() => expect(screen.getByText("Não foi possível buscar.")).toBeInTheDocument());
});
