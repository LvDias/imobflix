import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it } from "vitest";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { renderSignedIn } from "../../shared/test-support";
import { FollowedDealsBlock } from "./followed-deals";

type Deal = components["schemas"]["MyFollowedDealDto"];

let deals: Deal[];
let reads: number;
const open = (permissions = ["property:read"], enabled = true, kind: "agency" | "individual" = "agency") =>
  renderSignedIn(<FollowedDealsBlock />, permissions, enabled, false, kind);

beforeEach(() => {
  reads = 0;
  deals = [
    { property_id: "a", code: "IM-0001", title: "Casa Exemplo", stage: "visit", since: "2026-12-23T15:00:00Z", customer_name: "Rui I." },
    { property_id: "a", code: "IM-0001", title: "Casa Exemplo", stage: "not_advanced", since: "2026-12-20T15:00:00Z", customer_name: null },
  ];
  server.use(
    http.get("*/api/followed-deals", () => {
      reads++;
      return HttpResponse.json({ data: deals });
    }),
  );
});

it("tells the last deals that moved, each with the way to the property", async () => {
  open();
  const rows = await screen.findAllByRole("listitem");
  expect(rows.map(({ textContent }) => textContent)).toEqual([
    "Casa ExemploIM-0001Rui I.Visita desde 23/12/2026",
    "Casa ExemploIM-0001ClienteNão avançou em 20/12/2026",
  ]);
  expect(within(rows[0]!).getByRole("link", { name: "Casa Exemplo" })).toHaveAttribute("href", "/imoveis/a");
  expect(screen.getByRole("heading", { level: 2, name: "Seus imóveis em negociação" })).toBeInTheDocument();
});

it("is not there without any", async () => {
  deals = [];
  const { container } = open();
  await waitFor(() => expect(reads).toBe(1));
  expect(container).toBeEmptyDOMElement();
});

it.each([
  ["while properties are off", ["property:read"], false, "agency"],
  ["without the permission", ["customer:read"], true, "agency"],
  ["by who sees every deal", ["property:read", "property:manage"], true, "agency"],
  ["in an individual account", ["property:read"], true, "individual"],
] as const)("is not asked for %s", async (_, permissions, enabled, kind) => {
  const { client, container } = open([...permissions], enabled, kind);
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(reads).toBe(0);
  expect(container).toBeEmptyDOMElement();
});
