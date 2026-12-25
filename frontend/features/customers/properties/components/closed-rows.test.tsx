import { screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { PropertyPage, type ExtraSection } from "@/features/properties/record/components/property-page";
import { flat, list, servePlaces } from "@/features/properties/shared/test-support";
import { server } from "@/test/server";
import type { Situation } from "../api/use-authorizations";
import type { PropertyOwner } from "../api/use-property";
import { AuthorizationSection } from "./authorization-section";
import { FilesSection } from "./files-section";
import { OwnersSection } from "./owners-section";
import { RegistryNumberSection } from "./registry-number-section";
import { RentalSection } from "./rental-section";

vi.mock("next/navigation", () => ({
  useRouter: () => ({ replace: vi.fn(), back: vi.fn(), push: vi.fn() }),
  useSearchParams: () => new URLSearchParams(),
}));

const at = `*/api/properties/${flat.id}`;
// As in role.rs.
const assistant = ["member:read", "customer:read", "customer:write", "property:read", "property:write"];
const extra: ExtraSection[] = [
  { id: "proprietarios", title: "Proprietários", group: "people", permission: "customer:read", Content: OwnersSection },
  { id: "autorizacao", title: "Autorização para anunciar", group: "people", Content: AuthorizationSection },
  { id: "locacao", title: "Locação", group: "people", onlyForRent: true, Content: RentalSection },
  { id: "matricula", title: "Matrícula", group: "papers", permission: "customer:document", hidesItself: true, Content: RegistryNumberSection },
  { id: "arquivos", title: "Arquivos", group: "papers", permission: "customer:document", Content: FilesSection },
];
const bia: PropertyOwner = { contact_id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", is_removed: false };

let owners: PropertyOwner[];
let situations: Situation[];
let reads: string[];

beforeEach(() => {
  owners = [bia];
  situations = [{ purpose: "rent", standing: "in_force", starts_on: "2026-01-01", last_day: null }];
  reads = [];
  servePlaces();
  server.use(
    http.get(`${at}/*`, ({ request }) => void reads.push(new URL(request.url).pathname.split(`${flat.id}/`)[1]!)),
    http.get(at, () => HttpResponse.json({ data: { ...flat, purpose: "rent", status: "rented", sale_price_cents: null, rent_cents: 250_000 } })),
    http.get(`${at}/photos`, () => HttpResponse.json({ data: [], meta: { version: 1 } })),
    http.get(`${at}/history`, () => list([])),
    http.get(`${at}/owners`, () => HttpResponse.json({ data: { property_version: 1, owners } })),
    http.get(`${at}/authorizations/situation`, () => HttpResponse.json({ data: situations })),
    http.get(`${at}/rentals/situation`, () =>
      HttpResponse.json({ data: { is_rented: true, starts_on: "2026-01-01", ends_on: "2099-11-30" } }),
    ),
  );
});

const open = () => renderSignedIn(<PropertyPage id={flat.id} extra={extra} />, assistant, "individual", true, false, true);
const row = (name: string | RegExp) => screen.findByRole("button", { name, expanded: false });

it("tells an assistant no amount of the rental, and has no row of the papers", async () => {
  const { client } = open();
  const rental = await row("Locação Alugado até 30/11/2099");
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(rental).toHaveAccessibleName("Locação Alugado até 30/11/2099");
  expect(screen.getByRole("region", { name: "Locação" })).not.toHaveTextContent("R$");
  for (const name of ["Matrícula", "Arquivos"]) expect(screen.queryByRole("heading", { name })).not.toBeInTheDocument();
  expect(reads.filter((path) => /registry|files|^rentals$|months/.test(path))).toEqual([]);
});

it("warns that there is no authorization", async () => {
  situations = [{ purpose: "rent", standing: null, starts_on: null, last_day: null }];
  open();
  const authorization = await row("Autorização para anunciar Sem autorização");
  expect(authorization.closest("section")!.querySelector("p svg")).toBeInTheDocument();
});

it.each<[string, PropertyOwner[]]>([
  ["Bia Inventada (removido)", [{ ...bia, is_removed: true }]],
  ["Bia Inventada e mais 2 (1 removido)", [bia, { ...bia, contact_id: "caio" }, { ...bia, contact_id: "dora", is_removed: true }]],
])("says which owner is among the removed customers: %s", async (text, all) => {
  owners = all;
  open();
  expect(await row(`Proprietários ${text}`)).toBeInTheDocument();
});
