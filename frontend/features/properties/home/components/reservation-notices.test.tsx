import { screen, waitFor, within } from "@testing-library/react";
import { http } from "msw";
import { beforeEach, expect, it } from "vitest";
import { server } from "@/test/server";
import { inventado, reservedUnit } from "../../developments/test-support";
import { list, renderSignedIn } from "../../shared/test-support";
import { ReservationNoticesBlock } from "./reservation-notices";

let reads: number;
const ended = { ends_at: "2027-01-05T17:00:00Z", is_deal_open: false, deal_id: null };
const units = [
  reservedUnit("n1", { id: "a" }),
  reservedUnit("n1", { id: "b", situation: "expired" }),
  reservedUnit(null, { id: "c", situation: "deal_ended", reservation: ended }),
];
const open = (units_enabled: boolean, permissions = ["property:read"]) =>
  renderSignedIn(<ReservationNoticesBlock />, permissions, true, true, "individual", false, units_enabled);

beforeEach(() => {
  reads = 0;
  server.use(
    http.get("*/api/developments/reservation-notices", () => {
      reads += 1;
      return list(units.map((unit) => ({ development_name: inventado.name, unit })));
    }),
  );
});

it("tells what is about to end, what ended and what lost its deal", async () => {
  open(true);
  const rows = await screen.findAllByRole("listitem");
  const unit = "Bloco A · Unidade 101, Residencial Inventado";
  expect(rows.map(({ textContent }) => textContent)).toEqual([
    `${unit}Vence em 05/01/2027 às 14:00`,
    `${unit}Venceu em 05/01/2027 às 14:00`,
    `${unit}O negócio desta reserva não está mais aberto.`,
  ]);
  expect(within(rows[0]).getByRole("link")).toHaveAttribute("href", `/imoveis/empreendimentos/${inventado.id}`);
  expect(screen.getByRole("heading", { name: "Reservas para responder (3)" })).toBeInTheDocument();
});

it.each([
  ["the units turned off", false, ["property:read"]],
  ["no permission", true, ["customer:read"]],
])("asks for nothing with %s", async (_, enabled, permissions) => {
  const { client, container } = open(enabled, permissions);
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(container).toBeEmptyDOMElement();
  expect(reads).toBe(0);
});
