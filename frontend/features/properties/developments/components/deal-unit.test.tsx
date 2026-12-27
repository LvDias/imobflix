import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useRef } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import { broker, list, refuse, renderSignedIn } from "../../shared/test-support";
import type { Unit } from "../api/use-units";
import { inventado, reservedUnit, twoBedrooms, unit101 } from "../test-support";
import { DealUnit } from "./deal-unit";

const at = `*/api/developments/${inventado.id}`;
const name = "Bloco A · Unidade 101";
const start = {
  id: "n1",
  version: 7,
  is_open: true,
  is_closed: false,
  development_id: inventado.id,
  floor_plan_id: twoBedrooms.id,
  unit_id: unit101.id as string | null,
};
let unit: Unit;
let registration_number: string | null;
let sent: unknown[];
let choose: ReturnType<typeof vi.fn<(version: number, unitId: string | null) => Promise<unknown>>>;

function Page({ deal }: { deal: typeof start }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <>
      <h2 ref={headingRef} tabIndex={-1}>
        Imóvel e valores
      </h2>
      <DealUnit deal={deal} onChoose={choose} onReload={async () => deal} headingRef={headingRef} />
      <Toaster />
    </>
  );
}
const open = (deal: Partial<typeof start> = {}, permissions = [...broker, "customer:read", "customer:write"]) =>
  renderSignedIn(<Page deal={{ ...start, ...deal }} />, permissions, true, true, "individual", true, true);
const press = async (button: string) => userEvent.click(await screen.findByRole("button", { name: button }));
const buttons = () => screen.queryAllByRole("button").map(({ textContent }) => textContent);

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-27T15:00:00Z"), toFake: ["Date"] });
  unit = unit101;
  registration_number = "R-1";
  sent = [];
  choose = vi.fn(async () => {});
  server.use(
    http.get(at, () => HttpResponse.json({ data: { ...inventado, registration_number, floor_plans: [twoBedrooms] } })),
    http.get(`${at}/units/${unit101.id}`, () => HttpResponse.json({ data: unit })),
  );
});

afterEach(() => {
  toast.dismiss();
  vi.useRealTimers();
});

it.each([
  ["available", unit101, {}, "Disponível", [`Reservar ${name}`, "Trocar unidade"]],
  ["reserved for it", reservedUnit("n1"), {}, "Até 05/01/2027 às 14:00", [`Renovar ${name}`, `Liberar ${name}`, "Trocar unidade"]],
  ["reserved for another", reservedUnit(null), {}, "Reservada para outro negócio.", ["Trocar unidade"]],
  [
    "with the reservation of another that expired",
    reservedUnit("n2", { situation: "expired" }),
    {},
    "Reserva vencida",
    [`Reservar ${name}`, "Trocar unidade"],
  ],
  ["sold", { ...unit101, situation: "sold" as const }, {}, "Vendida", ["Trocar unidade"]],
  ["in a deal that was lost", unit101, { is_open: false }, "Disponível", ["Trocar unidade"]],
  [
    "in a closed deal",
    reservedUnit("n1", {
      situation: "deal_ended",
      reservation: { ends_at: "2027-01-05T17:00:00Z", is_deal_open: false, deal_id: "n1" },
    }),
    { is_open: false, is_closed: true },
    "O negócio desta reserva não está mais aberto.",
    [`Liberar ${name}`, `Marcar como vendida ${name}`],
  ],
  ["reserved for another, in a closed deal", reservedUnit(null), { is_open: false, is_closed: true }, "Reservada para outro negócio.", []],
])("%s: says it, and offers what may be done", async (_, now, deal, text, offered) => {
  unit = now;
  open(deal);
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(buttons()).toEqual(offered);
  // Nothing about the reservation of somebody else, not even its end.
  if (text === "Reservada para outro negócio.") expect(screen.queryByText(/05\/01\/2027/)).not.toBeInTheDocument();
});

it("reserves after saying that nothing is reserved at the developer, and asks once more without the registration", async () => {
  registration_number = null;
  server.use(
    http.post(`${at}/units/${unit101.id}/reservation`, async ({ request }) => {
      sent.push(await request.json());
      unit = reservedUnit("n1", { version: 5 });
      return HttpResponse.json({ data: unit });
    }),
  );
  open();
  await press(`Reservar ${name}`);
  const dialog = await screen.findByRole("dialog", { name: "Reservar unidade" });
  expect(
    within(dialog).getByText("Isto não reserva na construtora. Registre aqui depois que ela confirmar."),
  ).toBeInTheDocument();
  await userEvent.type(await within(dialog).findByLabelText("Reservada até"), "2027-01-05");
  await userEvent.type(within(dialog).getByLabelText("Hora"), "14:00");
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await within(dialog).findByText("Confirme que você já conferiu a reserva com a construtora.")).toBeInTheDocument();
  expect(sent).toEqual([]);
  await userEvent.click(within(dialog).getByRole("checkbox", { name: /^O registro de incorporação não foi informado\./ }));
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Reserva registrada.")).toBeInTheDocument();
  expect(sent).toEqual([
    {
      version: 4,
      deal_id: "n1",
      action_id: expect.any(String),
      ends_at: "2027-01-05T17:00:00.000Z",
      accepts_missing_registration: true,
    },
  ]);
  expect(await screen.findByText("Até 05/01/2027 às 14:00")).toBeInTheDocument();
});

it("loses to who reserved first: says so, keeps what was typed, and never says who", async () => {
  const text = "Esta unidade acabou de ser reservada.";
  server.use(
    http.post(`${at}/units/${unit101.id}/reservation`, () => {
      unit = reservedUnit(null, { version: 5 });
      return refuse(409, text, null, "refused");
    }),
  );
  open();
  await press(`Reservar ${name}`);
  const dialog = await screen.findByRole("dialog");
  const day = await within(dialog).findByLabelText("Reservada até");
  await userEvent.type(day, "2027-01-05");
  await userEvent.type(within(dialog).getByLabelText("Hora"), "14:00");
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await within(dialog).findByText(text)).toBeInTheDocument();
  expect(day).toHaveValue("2027-01-05");
  expect(await screen.findByText("Reservada para outro negócio.")).toBeInTheDocument();
});

it("releases, and lands on the unit when the button is gone", async () => {
  unit = reservedUnit("n1");
  server.use(
    http.delete(`${at}/units/${unit101.id}/reservation`, () => {
      unit = { ...unit101, version: 5 };
      return HttpResponse.json({ data: unit });
    }),
  );
  open();
  await press(`Liberar ${name}`);
  const question = await screen.findByRole("alertdialog", { name: "Liberar a reserva?" });
  await userEvent.click(within(question).getByRole("button", { name: "Liberar" }));
  expect(await screen.findByText("Reserva liberada.")).toBeInTheDocument();
  expect(await screen.findByRole("button", { name: `Reservar ${name}` })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: `Liberar ${name}` })).not.toBeInTheDocument();
  await waitFor(() => expect(screen.getByText(name, { selector: "p" })).toHaveFocus());
});

it("chooses among the units of the floor plan, never a sold one, and says what stays reserved", async () => {
  unit = reservedUnit("n1");
  const other = { ...unit101, id: "0193e0a0-0000-7000-8000-0000000000c2", number: "102" };
  const sold = { ...unit101, id: "0193e0a0-0000-7000-8000-0000000000c3", number: "103", situation: "sold" as const };
  let asked = "";
  server.use(
    http.get(`${at}/units`, ({ request }) => {
      asked = new URL(request.url).searchParams.get("floor_plan_id") ?? "";
      return list([unit, other, sold]);
    }),
  );
  open();
  await press("Trocar unidade");
  const dialog = await screen.findByRole("dialog", { name: "Trocar unidade" });
  expect(await within(dialog).findByRole("radio", { name: /Unidade 101/ })).toBeChecked();
  expect(asked).toBe(twoBedrooms.id);
  expect(within(dialog).getByRole("radio", { name: /Unidade 103/ })).toBeDisabled();
  const warning = "A reserva da unidade anterior continua até alguém liberar.";
  expect(within(dialog).queryByText(warning)).not.toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("radio", { name: /Unidade 102/ }));
  expect(within(dialog).getByText(warning)).toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(choose).toHaveBeenCalledWith(7, other.id));
});

it("takes the unit out of the deal with Nenhuma", async () => {
  server.use(http.get(`${at}/units`, () => list([unit])));
  open();
  await press("Trocar unidade");
  const dialog = await screen.findByRole("dialog");
  await userEvent.click(await within(dialog).findByRole("radio", { name: "Nenhuma" }));
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(choose).toHaveBeenCalledWith(7, null));
});

it("starts without a unit, and says when the floor plan has none", async () => {
  server.use(http.get(`${at}/units`, () => list([])));
  open({ unit_id: null });
  expect(await screen.findByText("Unidade não escolhida.")).toBeInTheDocument();
  await press("Escolher unidade");
  expect(await screen.findByText(/^Nenhuma unidade nesta planta\./)).toBeInTheDocument();
});
