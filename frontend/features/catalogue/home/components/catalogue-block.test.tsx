import { screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { expect, it } from "vitest";
import type { components } from "@/lib/api/schema";
import { noticesKey } from "@/lib/catalogue-keys";
import { server } from "@/test/server";
import { refuse, renderCatalogue } from "../../requests/components/test-support";
import { CatalogueBlock } from "./catalogue-block";

type Notices = components["schemas"]["CatalogueNoticesDto"];

let asked = 0;
function serve(answer: () => Response) {
  asked = 0;
  server.use(
    http.get("*/api/catalogue/notices", () => {
      asked += 1;
      return answer();
    }),
  );
}
const say = (data: Partial<Notices>) => () =>
  HttpResponse.json({ data: { offers_to_confirm: 0, waiting_requests: 0, lines: [], ...data } });
const line = (index: number, kind: Notices["lines"][number]["kind"] = "asked") => ({
  kind,
  request_id: `r${index}`,
  code: `IM-000${index}`,
  professional_name: "Bruno Inventado",
});

it("has up to 5 lines, the offers that wait for the captor first, and each leads to its place", async () => {
  serve(say({ offers_to_confirm: 1, lines: [line(1), line(2, "released"), line(3), line(4), line(5)] }));
  renderCatalogue(<CatalogueBlock />);
  const links = await screen.findAllByRole("link");
  expect(links.map((link) => link.textContent)).toEqual([
    "1 imóvel seu espera a sua confirmação para voltar ao catálogo.",
    "Bruno Inventado pediu o endereço do imóvel IM-0001.",
    "Endereço liberado: imóvel IM-0002, de Bruno Inventado.",
    "Bruno Inventado pediu o endereço do imóvel IM-0003.",
    "Bruno Inventado pediu o endereço do imóvel IM-0004.",
  ]);
  expect(links.slice(0, 3).map((link) => link.getAttribute("href"))).toEqual([
    "/imoveis/catalogo/meus",
    "/imoveis/catalogo/pedidos#pedido-r1",
    "/imoveis/catalogo/pedidos?ver=enviados&situacao=liberados#pedido-r2",
  ]);
});

it.each([
  ["nothing new", say({ waiting_requests: 3 })],
  ["a failure", () => refuse(500)],
  ["an account that does not take part now", () => refuse(404, "not_found")],
])("shows nothing with %s", async (_what, answer) => {
  serve(answer);
  const { client, container } = renderCatalogue(<CatalogueBlock />);
  await waitFor(() => expect(client.getQueryState(noticesKey)?.fetchStatus).toBe("idle"));
  expect(asked).toBe(1);
  expect(container.textContent).toBe("");
  expect(screen.queryByRole("heading")).not.toBeInTheDocument();
});

it.each([
  ["the catalogue off", { catalogue_enabled: false }],
  ["who only looks", { permissions: ["property:read"] }],
])("asks for nothing with %s", async (_who, user) => {
  serve(say({ lines: [line(1)] }));
  renderCatalogue(<CatalogueBlock />, user);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(asked).toBe(0);
  expect(screen.queryByRole("link")).not.toBeInTheDocument();
});
