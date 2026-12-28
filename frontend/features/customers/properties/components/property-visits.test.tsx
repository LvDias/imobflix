import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import { PropertyVisits } from "./property-visits";

type Visit = components["schemas"]["FollowUpDto"];
const property = { id: "imovel", code: "IM-0042", title: "Casa Exemplo" };
const visit = (id: string, contact: Visit["contact"]): Visit => ({
  id,
  action: "Visita: Casa Exemplo",
  due_on: "2026-01-10",
  due_time: "10:00",
  contact,
  assignee: { id: "membro-ana", name: "Ana Exemplo" },
  visit: { property_id: "imovel", property_code: "IM-0042", note: null },
});
const bia = { id: "bia", name: "Bia Inventada" };
const note = "Conta só as visitas dos clientes que você pode ver, marcadas em Marcar visita e concluídas com Aconteceu. Visitas concluídas antes de esta lista existir podem não entrar.";

let answers: Record<string, { data: Visit[]; customers: number }>;
const asked = vi.fn();

function open({ isOn = true, permissions = ["customer:read", "customer:write", "property:read"] } = {}) {
  const view = renderSignedIn(
    <PropertyVisits id="visitas" title="Visitas" property={property} />,
    permissions,
    "agency",
    true,
    false,
    false,
    true,
  );
  act(() => {
    view.client.setQueryData(currentUserKey, (user: object | undefined) => user && { ...user, property_visits_enabled: isOn });
  });
  return view;
}
const block = async () => within(await screen.findByRole("region", { name: "Visitas" }));

beforeEach(() => {
  asked.mockClear();
  serveMembers();
  answers = { scheduled: { data: [], customers: 0 }, happened: { data: [], customers: 0 } };
  server.use(
    http.get("*/api/properties/imovel/visits", ({ request }) => {
      const state = new URL(request.url).searchParams.get("state") ?? "";
      asked(state);
      const answer = answers[state];
      return HttpResponse.json({ ...answer, meta: { page: 1, per_page: 20, total: answer?.data.length ?? 0 } });
    }),
  );
});

it("counts the visits that happened and their customers, apart from the scheduled ones", async () => {
  const inDeal = visit("terceira", { id: "caio", name: "Caio Inventado", access: "deal" });
  const erased = visit("quarta", { id: "eva", name: "Pessoa removida", is_removed: true });
  answers = {
    scheduled: { data: [visit("marcada", { id: "rui", name: "Rui Inventado" })], customers: 1 },
    happened: { data: [visit("primeira", bia), visit("segunda", bia), inDeal, erased], customers: 3 },
  };
  open();
  const shown = await block();
  expect(await shown.findByText("4 visitas, de 3 clientes.")).toBeInTheDocument();
  expect(await shown.findByRole("button", { name: "Concluir: Visita: Casa Exemplo" })).toBeInTheDocument();
  expect(shown.getAllByRole("link", { name: "Bia Inventada" })).toHaveLength(2);
  expect(shown.getAllByText("10/01/2026 às 10:00").length).toBeGreaterThanOrEqual(4);
  expect(shown.queryByRole("link", { name: "Caio Inventado" })).not.toBeInTheDocument();
  expect(shown.getByText("Caio Inventado")).toBeInTheDocument();
  expect(shown.queryByRole("link", { name: "Pessoa removida" })).not.toBeInTheDocument();
  expect(shown.getByText("Pessoa removida")).toBeInTheDocument();
  expect(shown.getByText(note)).toBeInTheDocument();
});

it("says the same note with nothing to show, and schedules a visit to this property", async () => {
  open();
  const shown = await block();
  expect(await shown.findByText("Nenhuma visita marcada.")).toBeInTheDocument();
  expect(await shown.findByText("Nenhuma visita aconteceu ainda.")).toBeInTheDocument();
  expect(shown.getByText(note)).toBeInTheDocument();
  await userEvent.click(shown.getByRole("button", { name: "Marcar visita" }));
  const sheet = within(await screen.findByRole("dialog", { name: "Marcar visita" }));
  expect(sheet.getByLabelText("Imóvel ou lugar")).toHaveValue("Casa Exemplo");
  expect(sheet.getByText(/IM-0042/)).toBeInTheDocument();
});

it("offers no button to who does not write customers", async () => {
  open({ permissions: ["customer:read", "property:read"] });
  expect(await (await block()).findByText("Nenhuma visita marcada.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Marcar visita" })).not.toBeInTheDocument();
});

it("shows and asks nothing while it is off", async () => {
  const { container } = open({ isOn: false });
  await waitFor(() => expect(container).toBeEmptyDOMElement());
  expect(asked).not.toHaveBeenCalled();
});
