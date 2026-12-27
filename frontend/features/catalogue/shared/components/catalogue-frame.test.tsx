import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useState } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import { CatalogueOnly } from "@/components/shared/page-permission";
import { PropertyAreas } from "@/features/properties/shared/components/property-areas";
import { ApiError } from "@/lib/api/client";
import { offerKey, offersKey, participationKey } from "@/lib/catalogue-keys";
import { server } from "@/test/server";
import { notFound, participation, refuse, renderCatalogue, serveParticipation } from "../test-support";
import { limitText } from "../text";
import { CatalogueFrame } from "./catalogue-frame";
import { CatalogueWatch } from "./catalogue-watch";

const route = vi.hoisted(() => ({ pathname: "/imoveis/catalogo", push: vi.fn() }));
vi.mock("next/navigation", () => ({ usePathname: () => route.pathname, useRouter: () => ({ push: route.push }) }));

const frame = (
  <CatalogueOnly>
    <CatalogueFrame areas={<PropertyAreas active="catalogue" />}>
      <p>Página do catálogo</p>
    </CatalogueFrame>
  </CatalogueOnly>
);

let asked: string[] = [];
server.events.on("request:start", ({ request }) => void asked.push(new URL(request.url).pathname));

beforeEach(() => {
  asked = [];
  route.pathname = "/imoveis/catalogo";
  route.push.mockReset();
});

it.each([
  ["the switch off", { catalogue_enabled: false }],
  ["who does not see properties", { permissions: ["workspace:write"] }],
])("with %s there is no link, no request and no page", async (_which, user) => {
  renderCatalogue(
    <>
      <PropertyAreas active="properties" />
      {frame}
    </>,
    user,
  );
  expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeInTheDocument();
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(screen.queryByRole("link", { name: "Catálogo" })).not.toBeInTheDocument();
  expect(asked).toEqual([]);
});

it("shows the parts, and how many requests wait", async () => {
  serveParticipation({}, 2);
  renderCatalogue(frame);
  expect(await screen.findByText("Página do catálogo")).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Encontrar" })).toHaveAttribute("aria-current", "page");
  const requests = await screen.findByRole("link", { name: /^Pedidos de endereço.*2 para ver$/ });
  expect(requests).toHaveAttribute("href", "/imoveis/catalogo/pedidos");
  // Reading the list is what marks the requests as seen.
  expect(asked).not.toContain("/api/catalogue/requests/received");
});

it("an assistant does not see the requests, nor asks how many wait", async () => {
  serveParticipation();
  renderCatalogue(frame, { permissions: ["property:read"] });
  expect(await screen.findByRole("link", { name: "Meus no catálogo" })).toBeInTheDocument();
  expect(screen.queryByRole("link", { name: /Pedidos/ })).not.toBeInTheDocument();
  expect(asked).not.toContain("/api/catalogue/notices");
});

it("the first time takes the place of the page, and opens it with the number and the rules accepted", async () => {
  const sent: unknown[] = [];
  serveParticipation({ is_open: false, accepted_rules_version: null, partner_whatsapp: null, version: 0 });
  server.use(
    http.put("*/api/catalogue/participation", async ({ request }) => {
      sent.push(await request.json());
      return HttpResponse.json({ data: participation() });
    }),
  );
  renderCatalogue(frame);
  expect(await screen.findByRole("heading", { level: 2, name: "Entre no catálogo" })).toBeInTheDocument();
  expect(screen.queryByText("Página do catálogo")).not.toBeInTheDocument();
  expect(screen.getByLabelText("WhatsApp para parceiros")).toHaveValue("");
  const accept = screen.getByRole("checkbox", { name: "Li e aceito as regras do catálogo." });
  expect(accept).not.toBeChecked();

  await userEvent.type(screen.getByLabelText("WhatsApp para parceiros"), "62999990000");
  await userEvent.click(screen.getByRole("button", { name: "Entrar no catálogo" }));
  expect(await screen.findByText("Marque para continuar.")).toBeInTheDocument();
  expect(sent).toEqual([]);

  await userEvent.click(accept);
  await userEvent.click(screen.getByRole("button", { name: "Entrar no catálogo" }));
  expect(await screen.findByText("Página do catálogo")).toBeInTheDocument();
  expect(sent).toEqual([{ version: 0, partner_whatsapp: "+5562999990000", accepted_rules_version: 1 }]);
  await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Catálogo" })).toHaveFocus());
});

it("accepts only the text on the screen: rules newer than the page are refused", async () => {
  const sent: { accepted_rules_version: number }[] = [];
  serveParticipation({ is_open: false, rules_version: 2 });
  server.use(
    http.put("*/api/catalogue/participation", async ({ request }) => {
      sent.push((await request.json()) as (typeof sent)[number]);
      return HttpResponse.json(
        { error: { code: "validation_error", field: "accepted_rules_version", message: "As regras mudaram. Recarregue a página." } },
        { status: 422 },
      );
    }),
  );
  renderCatalogue(frame);
  expect(await screen.findByRole("heading", { level: 2, name: "As regras do catálogo mudaram" })).toBeInTheDocument();
  expect(screen.getByLabelText("WhatsApp para parceiros")).toHaveValue("(62) 99999-0000");
  await userEvent.click(screen.getByRole("checkbox"));
  await userEvent.click(screen.getByRole("button", { name: "Entrar no catálogo" }));
  expect(await screen.findByText("As regras mudaram. Recarregue a página.")).toBeInTheDocument();
  expect(sent.map(({ accepted_rules_version }) => accepted_rules_version)).toEqual([1]);
  expect(screen.queryByText("Página do catálogo")).not.toBeInTheDocument();
});

it("who cannot accept is told who can", async () => {
  serveParticipation({ is_open: false, accepted_rules_version: null });
  renderCatalogue(frame, { permissions: ["property:read"] });
  expect(await screen.findByText("O titular ou um administrador precisa entrar no catálogo primeiro.")).toBeInTheDocument();
  expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
});

it("with something missing, gives one reason and its way", async () => {
  serveParticipation({ is_open: false, missing: ["creci", "photo"], has_offers: true });
  renderCatalogue(frame);
  expect(await screen.findByText("O CRECI do seu perfil não está ativo.")).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Conferir CRECI" })).toHaveAttribute("href", "/configuracoes/perfil?etapa=creci");
  expect(screen.queryByText("Falta a foto no seu perfil.")).not.toBeInTheDocument();
  expect(screen.getByText(/Seus imóveis também saíram do catálogo/)).toBeInTheDocument();
});

it("a blocked account reads no reason", async () => {
  serveParticipation({ is_open: false, is_blocked: true, missing: ["photo"], has_offers: true });
  renderCatalogue(frame);
  expect(await screen.findByText("O catálogo está fechado para você. Fale com o suporte.")).toBeInTheDocument();
  expect(screen.queryByText(/foto|Seus imóveis/)).not.toBeInTheDocument();
});

it("when the account stops taking part, what was read leaves the memory", async () => {
  serveParticipation();
  const { client } = renderCatalogue(frame);
  expect(await screen.findByText("Página do catálogo")).toBeInTheDocument();
  client.setQueryData(offerKey("um"), { title: "Casa" });
  serveParticipation({ is_open: false, missing: ["photo"] });
  await act(() => client.invalidateQueries({ queryKey: participationKey }));
  expect(await screen.findByText("Falta a foto no seu perfil.")).toBeInTheDocument();
  await waitFor(() => expect(client.getQueryData(offerKey("um"))).toBeUndefined());
});

// As the layout of the site has it: around every page.
function Site() {
  const [isInside, setInside] = useState(true);
  return (
    <>
      <CatalogueWatch />
      <button onClick={() => setInside(false)}>Agenda</button>
      {isInside && frame}
    </>
  );
}

it("another page of the site does not make the list be read again", async () => {
  serveParticipation();
  const { client } = renderCatalogue(<Site />);
  expect(await screen.findByText("Página do catálogo")).toBeInTheDocument();
  client.setQueryData([...offersKey, "um"], { data: [] });
  await userEvent.click(screen.getByRole("button", { name: "Agenda" }));
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(client.getQueryData([...offersKey, "um"])).toEqual({ data: [] });
});

it("the switch that goes off with the page open is a page not found", async () => {
  serveParticipation();
  const { client } = renderCatalogue(<Site />);
  expect(await screen.findByText("Página do catálogo")).toBeInTheDocument();
  server.use(
    http.get("*/api/catalogue/participation", notFound),
    http.get("*/api/me", () => refuse(500, "internal_error")),
  );
  await act(() => client.invalidateQueries({ queryKey: participationKey }));
  expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeInTheDocument();
  expect(screen.queryByText("Página do catálogo")).not.toBeInTheDocument();
});

it("tells the limits of a minute, of the day and of the 30 days apart", () => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-27T15:00:00Z") });
  const limit = (code: string, seconds: number) =>
    new ApiError(new Response(null, { status: 429, headers: { "Retry-After": String(seconds) } }), { error: { code, message: "" } });
  expect(limitText(limit("rate_limited", 60), "list")).toBe("Muitas tentativas. Tente de novo em 1 minuto.");
  expect(limitText(limit("daily_limit_reached", 43_200), "offer")).toBe(
    "Você chegou ao limite de consultas de hoje. O catálogo volta amanhã.",
  );
  expect(limitText(limit("daily_limit_reached", 5 * 86_400), "list")).toBe(
    "Você chegou ao limite de imóveis vistos nos últimos 30 dias. O catálogo volta em 01/01/2027.",
  );
  expect(limitText(limit("daily_limit_reached", 5 * 86_400), "offer")).toBe(
    "Você chegou ao limite de imóveis abertos nos últimos 30 dias. Volta a abrir em 01/01/2027.",
  );
  vi.useRealTimers();
});
