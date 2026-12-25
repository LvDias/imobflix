import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import type { PropertyArrival } from "../api/use-property-arrival";
import { PropertyArrivalCard } from "./property-arrival-card";

const nothing: PropertyArrival = {
  arrived_at: "2026-12-24T01:00:00Z",
  reviewed_at: null,
  authorization: null,
  missing_files: [],
  missing_files_count: 0,
  has_rental_without_party: false,
};
const everything = ["customer:read", "property:read", "property:write"];
const bia = { contact_id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", is_removed: false };

let arrival: PropertyArrival | null;
let owners: (typeof bia)[];
let reads: string[];
let review: () => Response;

beforeEach(() => {
  arrival = nothing;
  owners = [bia];
  reads = [];
  review = () => {
    if (arrival) arrival = { ...arrival, reviewed_at: "2026-12-25T15:00:00Z" };
    return new HttpResponse(null, { status: 204 });
  };
  server.use(
    http.get("*/api/properties/imovel/arrival", () => {
      reads.push("arrival");
      return HttpResponse.json({ data: arrival });
    }),
    http.get("*/api/properties/imovel/owners", () => {
      reads.push("owners");
      return HttpResponse.json({ data: { owners, property_version: 1 } });
    }),
    http.post("*/api/properties/imovel/arrival/reviewed", () => review()),
  );
});

function open(permissions = everything, kind: "agency" | "individual" = "individual", purpose: "sale" | "rent" = "rent") {
  return renderSignedIn(
    <>
      <PropertyArrivalCard property={{ id: "imovel", version: 1, code: "IM-0007", purpose }} />
      {["proprietarios", "autorizacao", "locacao"].map((id) => (
        <h2 key={id} id={id} tabIndex={-1}>
          {id}
        </h2>
      ))}
    </>,
    permissions,
    kind,
    true,
  );
}
const card = async () => within(await screen.findByRole("region", { name: "Este imóvel chegou de uma imobiliária" }));

it("says only what every arrival has when there is nothing else", async () => {
  open();
  const shown = await card();
  expect(shown.getByText("Em 23/12/2026.")).toBeInTheDocument();
  await waitFor(() => expect(reads).toContain("owners"));
  expect(shown.getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
    "O código agora é IM-0007. As anotações internas não vieram.",
    "Título, descrição, legendas e nomes de arquivos vieram como estavam e podem citar outra pessoa. Confira antes de publicar.",
  ]);
});

it("says what to check, and leads to each section", async () => {
  arrival = { ...nothing, authorization: "ended_with_departure", missing_files: ["authorization", "contract"], missing_files_count: 2, has_rental_without_party: true };
  owners = [];
  open();
  const shown = await card();
  expect(await shown.findByText("O imóvel está sem proprietário.")).toBeInTheDocument();
  expect(shown.getByText(/chegou encerrada no dia da sua saída/)).toBeInTheDocument();
  expect(shown.getByText("2 arquivos não vieram. Peça de novo a quem assinou ou ao proprietário.")).toBeInTheDocument();
  expect(shown.getByText(/^Uma locação encerrada chegou sem os dados de uma das partes/)).toBeInTheDocument();
  for (const [button, section] of [
    ["Ir para Proprietários", "proprietarios"],
    ["Ir para Autorização", "autorizacao"],
    ["Ir para Locação", "locacao"],
  ]) {
    await userEvent.click(shown.getByRole("button", { name: button }));
    expect(screen.getByRole("heading", { name: section })).toHaveFocus();
  }
});

it("has no way to a section that the page does not have", async () => {
  arrival = { ...nothing, authorization: "given_to_captor", missing_files: ["contract"], missing_files_count: 1, has_rental_without_party: true };
  open(everything, "individual", "sale");
  const shown = await card();
  expect(shown.getByText(/Confira com o proprietário se continua valendo/)).toBeInTheDocument();
  expect(shown.getByText(/^1 arquivo não veio\./)).toBeInTheDocument();
  expect(shown.queryByRole("button", { name: "Ir para Locação" })).not.toBeInTheDocument();
});

it("is checked once, and keeps only from where it came", async () => {
  open();
  await userEvent.click((await card()).getByRole("button", { name: "Já conferi" }));
  await waitFor(() => expect(screen.queryByRole("listitem")).not.toBeInTheDocument());
  const shown = await card();
  expect(shown.queryByRole("button")).not.toBeInTheDocument();
  expect(shown.getByRole("heading")).toHaveFocus();
});

it("keeps what to check when it was not saved", async () => {
  review = () => HttpResponse.json({ error: { code: "x", field: null, message: "x" } }, { status: 422 });
  open();
  await userEvent.click((await card()).getByRole("button", { name: "Já conferi" }));
  expect(await screen.findByRole("alert")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Já conferi" })).toBeInTheDocument();
  expect(screen.getAllByRole("listitem")).toHaveLength(2);
});

it("does not ask for the owners without customer:read, nor offer to check to who only reads", async () => {
  owners = [];
  open(["property:read"]);
  const shown = await card();
  expect(shown.queryByRole("button")).not.toBeInTheDocument();
  expect(reads).toEqual(["arrival"]);
});

it("shows nothing for one that did not arrive", async () => {
  arrival = null;
  open();
  await waitFor(() => expect(reads).toEqual(["arrival"]));
  expect(screen.queryByRole("region")).not.toBeInTheDocument();
});

it("asks nothing in an agency", async () => {
  const { client } = open(everything, "agency");
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(reads).toEqual([]);
});

it("says the kind of each file that did not come, and never a name", async () => {
  arrival = { ...nothing, missing_files_count: 3, missing_files: ["authorization", "contract", "inspection"] };
  open();
  const shown = await card();
  const list = within(shown.getByText(/^3 arquivos não vieram\./)).getByRole("list");
  expect(within(list).getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
    "Autorização assinada",
    "Contrato de locação",
    "Vistoria",
  ]);
});
