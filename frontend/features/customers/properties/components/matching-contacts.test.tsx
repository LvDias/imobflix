import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { MatchingContacts } from "./matching-contacts";

const title = "Quem procura um imóvel como este";
const property = { id: "imovel", version: 1, category: "house", city: "Goiânia", district: "Setor Bueno" } as const;
const bia: components["schemas"]["MatchingContactDto"] = {
  contact_id: "bia",
  name: "Bia Inventada",
  search: { purpose: "sale", districts: [], categories: ["house"], price_to_cents: 50_000_000 },
};

let answer: Omit<components["schemas"]["MatchingContactListResponse"], "meta">;
const asked = vi.fn();

const open = (isOn = true) =>
  renderSignedIn(
    <MatchingContacts id="quem-procura" title={title} property={property} />,
    ["customer:read", "property:read"],
    "agency",
    true,
    false,
    false,
    undefined,
    undefined,
    false,
    false,
    isOn || undefined,
  );
const block = async () => within(await screen.findByRole("region", { name: title }));

beforeEach(() => {
  answer = { data: [bia], is_available: true };
  asked.mockClear();
  server.use(
    http.get("*/api/properties/imovel/matching-contacts", () => {
      asked();
      return HttpResponse.json({ ...answer, meta: { page: 1, per_page: 10, total: answer.data.length } });
    }),
  );
});

it("shows each customer with the reasons", async () => {
  open();
  const shown = await block();
  expect(await shown.findByRole("link", { name: "Bia Inventada" })).toHaveAttribute("href", "/clientes/bia");
  for (const reason of ["Quer comprar", "Quer casa", "Pode pagar até R$ 500.000,00"]) {
    expect(shown.getByText(reason)).toBeInTheDocument();
  }
  expect(shown.getByText(/O Imobflix não avisa o cliente\.$/)).toBeInTheDocument();
});

it.each([
  [true, "Nenhum cliente seu procura um imóvel como este."],
  [false, "Este imóvel não está disponível. Quando estiver, aqui aparece quem procura um como ele."],
])("says why it is empty, available %s", async (is_available, text) => {
  answer = { data: [], is_available };
  open();
  expect(await (await block()).findByText(text)).toBeInTheDocument();
  expect(screen.queryByRole("link")).not.toBeInTheDocument();
});

it("shows and asks nothing while it is off", async () => {
  const { container } = open(false);
  await waitFor(() => expect(container).toBeEmptyDOMElement());
  expect(asked).not.toHaveBeenCalled();
});
