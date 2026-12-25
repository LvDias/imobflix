import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it } from "vitest";
import { server } from "@/test/server";
import { list, renderSignedIn } from "../../shared/test-support";
import { PriceListNoticesBlock } from "./price-list-notices";

let reads: number;
let notices: unknown[];

beforeEach(() => {
  reads = 0;
  notices = [
    { development_id: "a", development_name: "Residencial Inventado", ends_on: "2027-01-31", state: "expired" },
    { development_id: "b", development_name: "Loteamento Fictício", ends_on: "2027-02-05", state: "in_force" },
  ];
  server.use(
    http.get("*/api/developments/price-list-notices", () => {
      reads += 1;
      return list(notices, notices.length && 7);
    }),
  );
});

it("tells the lists that ended from the ones about to end", async () => {
  renderSignedIn(<PriceListNoticesBlock />, ["property:read"], true, true);
  const rows = await screen.findAllByRole("listitem");
  expect(rows.map(({ textContent }) => textContent)).toEqual([
    "Residencial InventadoVenceu em 31/01/2027Vencida",
    "Loteamento FictícioVence em 05/02/2027",
  ]);
  expect(within(rows[0]).getByRole("link")).toHaveAttribute("href", "/imoveis/empreendimentos/a");
  expect(screen.getByRole("link", { name: "Ver empreendimentos (mais 5)" })).toHaveAttribute("href", "/imoveis/empreendimentos");
  expect(screen.getByRole("heading", { name: /Tabelas de preços vencendo ou vencidas.*7/ })).toBeInTheDocument();
});

it.each([
  ["nothing to say", ["property:read"], true, 1],
  ["developments turned off", ["property:read"], false, 0],
  ["no permission", ["customer:read"], true, 0],
])("shows nothing with %s", async (_, permissions, enabled, expected) => {
  notices = [];
  const { client, container } = renderSignedIn(<PriceListNoticesBlock />, permissions, true, enabled);
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(container).toBeEmptyDOMElement();
  expect(reads).toBe(expected);
});

it("shows nothing when it fails", async () => {
  server.use(http.get("*/api/developments/price-list-notices", () => HttpResponse.json({}, { status: 400 })));
  const { client, container } = renderSignedIn(<PriceListNoticesBlock />, ["property:read"], true, true);
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(container).toBeEmptyDOMElement();
});
