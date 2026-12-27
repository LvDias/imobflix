import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import { broker, list, refuse, renderSignedIn } from "../../shared/test-support";
import type { Development } from "../api/use-developments";
import type { Unit } from "../api/use-units";
import { inventado, reservedUnit, twoBedrooms, unit101 } from "../test-support";
import { UnitsSection } from "./units-section";

const at = `*/api/developments/${inventado.id}/units`;
const everything = [...broker, "customer:read", "customer:write"];
const name = "Bloco A · Unidade 101";
let units: Unit[];
let removed: Unit[];
let sent: unknown[];

const open = (development: Partial<Development> = {}, permissions = everything) =>
  renderSignedIn(
    <>
      <UnitsSection
        id="unidades"
        title="Unidades"
        development={{ ...inventado, floor_plans: [twoBedrooms], ...development }}
      />
      <Toaster />
    </>,
    permissions,
    true,
    true,
    "individual",
    permissions.includes("property:write"),
    true,
  );
const press = async (button: string) => userEvent.click(await screen.findByRole("button", { name: button }));
const buttons = (region: HTMLElement) => within(region).queryAllByRole("button").map(({ textContent }) => textContent);
const row = async () => (await screen.findByRole("heading", { level: 3, name })).closest("li")!;

// Answers with the unit as it is after the write, and keeps what was sent.
function takes(method: "post" | "put" | "delete", path: string, after: Unit) {
  server.use(
    http[method](`${at}${path}`, async ({ request }) => {
      sent.push(method === "delete" ? new URL(request.url).search : await request.json());
      units = after.is_removed ? [] : [after];
      return HttpResponse.json({ data: after }, { status: path ? 200 : 201 });
    }),
  );
}

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-27T15:00:00Z"), toFake: ["Date"] });
  units = [unit101];
  removed = [];
  sent = [];
  server.use(
    http.get(at, ({ request }) => list(new URL(request.url).searchParams.get("removed") === "true" ? removed : units)),
    http.get(`${at}/${unit101.id}`, () => HttpResponse.json({ data: units[0] })),
  );
});

afterEach(() => {
  toast.dismiss();
  vi.useRealTimers();
});

describe("each situation", () => {
  it.each([
    ["available", unit101, ["Disponível", "Conferida em 27/12/2026"], ["Marcar como conferida hoje"]],
    ["reserved", reservedUnit("n1"), ["Reservada", "Até 05/01/2027 às 14:00"], []],
    [
      "expired",
      reservedUnit("n1", { situation: "expired" }),
      ["Reserva vencida", "Venceu em 05/01/2027 às 14:00"],
      ["Renovar", "Liberar", "Marcar como vendida"],
    ],
    [
      "of a deal that the person does not see",
      reservedUnit(null, { situation: "expired" }),
      ["Reserva vencida"],
      ["Marcar como vendida"],
    ],
    [
      "of a deal that ended",
      reservedUnit(null, {
        situation: "deal_ended",
        reservation: { ends_at: "2027-01-05T17:00:00Z", is_deal_open: false, deal_id: null },
      }),
      ["Reservada", "O negócio desta reserva não está mais aberto."],
      ["Liberar", "Marcar como vendida"],
    ],
    ["sold", { ...unit101, situation: "sold" as const }, ["Vendida"], ["Desfazer venda"]],
  ])("%s: says it and offers what it asks for", async (_, unit, texts, offered) => {
    units = [unit];
    open();
    const shown = await row();
    for (const text of texts) expect(within(shown).getByText(text)).toBeInTheDocument();
    expect(shown).toHaveTextContent("Andar: 10 · 2 quartos com suítePreço da planta: R$ 596.000,00");
    expect(buttons(shown)).toEqual([...offered, "Mais ações"].map((label) => `${label} ${name}`));
    const link = within(shown).queryByRole("link", { name: `Ver negócio ${name}` });
    if (unit.reservation?.deal_id) expect(link).toHaveAttribute("href", "/negocios/n1");
    else expect(link).not.toBeInTheDocument();
  });
});

it("says that the official situation is the one of the developer, and what to do when there is nothing", async () => {
  units = [];
  open();
  expect(await screen.findByText("Nenhuma unidade ainda")).toBeInTheDocument();
  expect(screen.getByText("Cadastre só as unidades que você está negociando.")).toBeInTheDocument();
  expect(screen.getByText("A situação oficial é a da construtora.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Adicionar unidade" })).toBeInTheDocument();
});

it("asks for a floor plan before the first unit", async () => {
  units = [];
  open({ floor_plans: [] });
  expect(await screen.findByText("Cadastre uma planta para adicionar unidades.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Adicionar unidade" })).not.toBeInTheDocument();
});

it("who only reads sees the situation and the history, and changes nothing", async () => {
  units = [reservedUnit(null)];
  open({}, ["property:read"]);
  expect(buttons(await row())).toEqual([`Histórico ${name}`]);
  expect(screen.queryByRole("link", { name: /Ver negócio/ })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Adicionar unidade|Unidades removidas/ })).not.toBeInTheDocument();
});

it("who may not change customers does not answer a reservation", async () => {
  units = [reservedUnit(null, { situation: "expired" })];
  open({}, broker);
  expect(buttons(await row())).toEqual([`Marcar como vendida ${name}`, `Mais ações ${name}`]);
});

it("adds a unit with the only floor plan chosen, and shows a repeated number in its field", async () => {
  units = [];
  const repeated = "Já existe uma unidade com este bloco e número.";
  server.use(http.post(at, () => refuse(422, repeated, "number", "validation_error"), { once: true }));
  open();
  await press("Adicionar unidade");
  const dialog = await screen.findByRole("dialog", { name: "Adicionar unidade" });
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await within(dialog).findByText("Informe o número da unidade.")).toBeInTheDocument();
  const number = within(dialog).getByLabelText("Número da unidade");
  expect(number).toHaveAccessibleDescription(/Não escreva o nome do cliente\./);
  await userEvent.type(number, "101");
  await userEvent.type(within(dialog).getByLabelText("Bloco ou torre (se tiver)"), "A");
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await within(dialog).findByText(repeated)).toBeInTheDocument();
  await waitFor(() => expect(number).toHaveFocus());

  takes("post", "", unit101);
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Unidade adicionada.")).toBeInTheDocument();
  expect(await row()).toBeInTheDocument();
  expect(sent).toEqual([
    {
      action_id: expect.any(String),
      unit: { floor_plan_id: twoBedrooms.id, block: "A", number: "101", floor: null, price_cents: null },
    },
  ]);
});

it("releases only after the question, and lands on the unit when the button is gone", async () => {
  units = [reservedUnit("n1", { situation: "expired" })];
  takes("delete", `/${unit101.id}/reservation`, { ...unit101, version: 5 });
  open();
  await press(`Liberar ${name}`);
  const question = await screen.findByRole("alertdialog", { name: "Liberar a reserva?" });
  expect(question).toHaveTextContent("A unidade volta a ficar disponível aqui. Avise a construtora.");
  expect(sent).toEqual([]);
  await userEvent.click(within(question).getByRole("button", { name: "Liberar" }));
  expect(await screen.findByText("Reserva liberada.")).toBeInTheDocument();
  expect(sent).toEqual(["?version=4"]);
  expect(await screen.findByText("Disponível")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { level: 3, name })).toHaveFocus());
});

it("says why it was refused, and shows how the unit is now", async () => {
  const text = "Esta unidade está reservada. Libere a reserva antes de marcar como vendida.";
  server.use(
    http.put(`${at}/${unit101.id}/sale`, () => {
      units = [reservedUnit("n2", { version: 5 })];
      return refuse(409, text, null, "refused");
    }),
  );
  open();
  await press(`Mais ações ${name}`);
  await press(`Marcar como vendida ${name}`);
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Marcar como vendida" }));
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(await screen.findByText("Até 05/01/2027 às 14:00")).toBeInTheDocument();
});

it("renews with a day and a time in the future, in São Paulo", async () => {
  units = [reservedUnit("n1", { situation: "expired" })];
  takes("put", `/${unit101.id}/reservation`, reservedUnit("n1", { version: 5 }));
  open();
  await press(`Renovar ${name}`);
  const dialog = await screen.findByRole("dialog", { name: "Renovar reserva" });
  expect(within(dialog).getByText("Hoje vale até 05/01/2027 às 14:00.")).toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await within(dialog).findByText("Informe o dia e a hora.")).toBeInTheDocument();
  await userEvent.type(within(dialog).getByLabelText("Reservada até"), "2027-02-01");
  await userEvent.type(within(dialog).getByLabelText("Hora"), "10:30");
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Reserva renovada.")).toBeInTheDocument();
  expect(sent).toEqual([{ version: 4, ends_at: "2027-02-01T13:30:00.000Z" }]);
});

it("tells the history with both ends of a renewal, and no name for who left", async () => {
  server.use(
    http.get(`${at}/${unit101.id}/history`, () =>
      list([
        {
          kind: "renewed",
          from_ends_at: "2027-01-05T17:00:00Z",
          to_ends_at: "2027-02-01T13:30:00Z",
          changed_at: "2026-12-27T15:00:00Z",
          changed_by: { name: "Ana Exemplo" },
        },
        { kind: "added", from_ends_at: null, to_ends_at: null, changed_at: "2026-12-20T15:00:00Z", changed_by: null },
      ]),
    ),
  );
  open();
  await press(`Mais ações ${name}`);
  await press(`Histórico ${name}`);
  const dialog = await screen.findByRole("dialog", { name: `Histórico: ${name}` });
  const [renewed, added] = await within(dialog).findAllByRole("listitem");
  expect(renewed).toHaveTextContent(
    "Reserva renovada: de 05/01/2027 às 14:00 para 01/02/2027 às 10:30Ana Exemplo, 27/12/2026 12:00",
  );
  expect(added).toHaveTextContent("Unidade adicionadaAutor não disponível, 20/12/2026 12:00");
});

it("restores a removed unit", async () => {
  units = [];
  removed = [{ ...unit101, is_removed: true }];
  server.use(
    http.post(`${at}/${unit101.id}/restoration`, async ({ request }) => {
      sent.push(await request.json());
      [units, removed] = [[unit101], []];
      return HttpResponse.json({ data: unit101 });
    }),
  );
  open();
  await press("Unidades removidas");
  await press(`Restaurar ${name}`);
  expect(await screen.findByText("Unidade restaurada.")).toBeInTheDocument();
  expect(sent).toEqual([{ version: 4 }]);
  expect(await row()).toBeInTheDocument();
  expect(await screen.findByText("Nenhuma unidade removida.")).toBeInTheDocument();
});
