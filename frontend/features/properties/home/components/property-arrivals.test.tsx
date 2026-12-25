import { screen, waitFor } from "@testing-library/react";
import { http } from "msw";
import { beforeEach, expect, it } from "vitest";
import { server } from "@/test/server";
import { list, renderSignedIn, summary } from "../../shared/test-support";
import { PropertyArrivalsBlock } from "./property-arrivals";

let total: number;
let asked: string[];

beforeEach(() => {
  total = 3;
  asked = [];
  server.use(
    http.get("*/api/properties", ({ request }) => {
      asked.push(new URL(request.url).search);
      return list(total ? [summary({ is_new_arrival: true })] : [], total);
    }),
  );
});

it("counts the ones to check, and leads to them", async () => {
  renderSignedIn(<PropertyArrivalsBlock />, ["property:read"]);
  expect(await screen.findByRole("region", { name: "Imóveis que chegaram (3)" })).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Ver imóveis" })).toHaveAttribute("href", "/imoveis?chegada=pendentes");
  expect(asked).toEqual(["?arrival=pending&page=1&per_page=1"]);
});

it("is not there without any", async () => {
  total = 0;
  const { container } = renderSignedIn(<PropertyArrivalsBlock />, ["property:read"]);
  await waitFor(() => expect(asked).toHaveLength(1));
  expect(container).toBeEmptyDOMElement();
});

it.each([
  ["while properties are off", ["property:read"], false, "individual" as const],
  ["without the permission to read them", ["customer:read"], true, "individual" as const],
  ["in an agency", ["property:read"], true, "agency" as const],
])("reads nothing %s", async (_, permissions, enabled, kind) => {
  const { client, container } = renderSignedIn(<PropertyArrivalsBlock />, permissions, enabled, false, kind);
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(asked).toEqual([]);
  expect(container).toBeEmptyDOMElement();
});
