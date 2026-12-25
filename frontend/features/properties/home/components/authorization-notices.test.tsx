import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { renderSignedIn } from "../../shared/test-support";
import { AuthorizationNoticesBlock } from "./authorization-notices";

type Notice = components["schemas"]["PropertyAuthorizationNoticeDto"];
const notice: Notice = {
  property_id: "a",
  code: "IM-0001",
  title: "Casa Exemplo",
  purposes: ["sale", "rent"],
  ends_on: "2026-12-20",
  has_ended: true,
  is_urgent: true,
};

let notices: Notice[];
let reads: number;
let total: number | undefined;

beforeEach(() => {
  reads = 0;
  total = undefined;
  server.use(
    http.get("*/api/properties/authorization-notices", () => {
      reads++;
      return HttpResponse.json({ data: notices, meta: { page: 1, per_page: 5, total: total ?? notices.length } });
    }),
  );
});

describe("authorizations about to end, on Início", () => {
  it("tells the ones that ended from the last days and from the rest", async () => {
    notices = [
      notice,
      { ...notice, property_id: "b", title: "Lote Exemplo", purposes: ["sale"], ends_on: "2026-12-28", has_ended: false },
      { ...notice, property_id: "c", title: "Sala Exemplo", ends_on: "2027-01-15", has_ended: false, is_urgent: false },
    ];
    renderSignedIn(<AuthorizationNoticesBlock />, ["property:read"]);
    const rows = await screen.findAllByRole("listitem");
    expect(rows.map(({ textContent }) => textContent)).toEqual([
      "Casa ExemploIM-0001 · Venda e locaçãoVenceu em 20/12/2026Vencida",
      "Lote ExemploIM-0001 · VendaVence em 28/12/2026Últimos dias",
      "Sala ExemploIM-0001 · Venda e locaçãoVence em 15/01/2027",
    ]);
    expect(within(rows[0]).getByRole("link")).toHaveAttribute("href", "/imoveis/a");
    expect(screen.getByRole("link", { name: "Ver imóveis" })).toHaveAttribute(
      "href",
      "/imoveis?autorizacao=vencendo-ou-vencida",
    );
  });

  it("says how many are not in the block", async () => {
    notices = [notice];
    total = 9;
    renderSignedIn(<AuthorizationNoticesBlock />, ["property:read"]);
    expect(await screen.findByRole("link", { name: "Ver imóveis (mais 8)" })).toBeInTheDocument();
  });

  it.each([
    ["while properties are off", ["property:read"], false],
    ["without the permission to read them", ["customer:read"], true],
  ])("reads nothing %s", async (_, permissions, enabled) => {
    notices = [notice];
    const { client, container } = renderSignedIn(<AuthorizationNoticesBlock />, permissions, enabled);
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(reads).toBe(0);
    expect(container).toBeEmptyDOMElement();
  });

  it("is not there without any", async () => {
    notices = [];
    const { container } = renderSignedIn(<AuthorizationNoticesBlock />, ["property:read"]);
    await waitFor(() => expect(reads).toBe(1));
    expect(container).toBeEmptyDOMElement();
  });
});
