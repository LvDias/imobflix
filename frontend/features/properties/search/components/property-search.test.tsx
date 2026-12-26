import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { flat, list, refuse, renderSignedIn } from "../../shared/test-support";
import { PropertySearch } from "./property-search";

const sold = { ...flat, id: "vendido", code: "IM-0001", title: "Casa vendida", status: "sold" as const };
const rented = { ...flat, id: "locacao", code: "IM-0002", title: "Sala para alugar", purpose: "rent" as const, sale_price_cents: null };
const emptied = { ...flat, id: "anonimizado", code: "IM-0003", title: "Apartamento, Goiânia", status: "off_market" as const };
let asked: (string | null)[];
let onPick: ReturnType<typeof vi.fn<(property: unknown) => void>>;

const refusal = "Aqui não dá para buscar por CPF ou CNPJ. Busque por título, bairro ou código, como IM-0042.";
const label = "Buscar imóvel por título, bairro ou código";
const search = (text: string) => userEvent.type(screen.getByLabelText(label), text);

beforeEach(() => {
  asked = [];
  onPick = vi.fn<(property: unknown) => void>();
  server.use(
    http.get("*/api/properties", ({ request }) => {
      const params = new URL(request.url).searchParams;
      asked.push(params.get("text"));
      const anonymized = params.get("without_anonymized") === "true" ? [] : [emptied];
      return params.get("status") === "all" ? list([sold, rented, flat, ...anonymized]) : list([rented, flat]);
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
  expect(rows[0]).toHaveTextContent("Só para locação. Registre a locação na ficha do imóvel.");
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

it("leaves the anonymized out of the rows and of the total", async () => {
  renderSignedIn(<PropertySearch onPick={onPick} />);
  await search("ap");
  expect(await screen.findByText("3 imóveis encontrados.")).toBeInTheDocument();
  expect(screen.queryByText(emptied.code, { exact: false })).not.toBeInTheDocument();
});

it("refuses a code without IM like the list does, and teaches it", async () => {
  renderSignedIn(<PropertySearch onPick={onPick} />);
  await search("0042");
  expect(await screen.findByText(refusal)).toBeInTheDocument();
  await new Promise((resolve) => setTimeout(resolve, 400));
  expect(asked).toEqual([]);
});

it.each(["350.000", "Sobrados/casa 12"])("searches for a common text that has the look of a document: %s", async (text) => {
  renderSignedIn(<PropertySearch onPick={onPick} />);
  await search(text);
  expect(await screen.findByText("3 imóveis encontrados.")).toBeInTheDocument();
  expect(asked).toContain(text);
  expect(screen.queryByText(refusal)).not.toBeInTheDocument();
});

it("never sends a CPF in the address", async () => {
  renderSignedIn(<PropertySearch onPick={onPick} />);
  await search("529.982.247-25");
  expect(await screen.findByText(refusal)).toBeInTheDocument();
  await new Promise((resolve) => setTimeout(resolve, 400));
  expect(asked.filter((text) => text?.includes("247-25"))).toEqual([]);
});

it("looks at once for the text it opens with, which the person can change", async () => {
  renderSignedIn(<PropertySearch initialText=" Setor Bueno " onPick={onPick} />);
  expect(await screen.findByText("3 imóveis encontrados.")).toBeInTheDocument();
  expect(new Set(asked)).toEqual(new Set(["Setor Bueno"]));
  expect(onPick).not.toHaveBeenCalled();
  await userEvent.clear(screen.getByLabelText(label));
  await search("ap");
  await waitFor(() => expect(asked).toContain("ap"));
});

it.each([
  ["Setor Bueno, CPF 529.982.247-25", "Setor Bueno"],
  ["Setor Bueno, tel. (62) 99999-0000 e bia@exemplo.com", "Setor Bueno"],
  ["Setor Bueno 11.222.333/0001-81", "Setor Bueno"],
  ["Setor Bueno, 120 m², 3 quartos", "Setor Bueno, 120 m², 3 quartos"],
])("opens without the personal data of the text, and asks without it: %s", async (initialText, left) => {
  renderSignedIn(<PropertySearch initialText={initialText} onPick={onPick} />);
  expect(screen.getByLabelText(label)).toHaveValue(left);
  expect(await screen.findByText("3 imóveis encontrados.")).toBeInTheDocument();
  expect(new Set(asked)).toEqual(new Set([left]));
});

it.each(["529.982.247-25", "+55 62 99999-0000", "WhatsApp 62999990000, bia@exemplo.com"])(
  "opens empty and asks nothing when only personal data was there: %s",
  async (initialText) => {
    renderSignedIn(<PropertySearch initialText={initialText} onPick={onPick} />);
    expect(screen.getByLabelText(label)).toHaveValue("");
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(asked).toEqual([]);
  },
);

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
