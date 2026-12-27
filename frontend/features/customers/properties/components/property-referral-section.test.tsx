import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { PropertyReferralSection } from "./property-referral-section";

type Schemas = components["schemas"];
type Shown = React.ComponentProps<typeof PropertyReferralSection>["property"];

const rosa = { id: "rosa", name: "Rosa Exemplo" };
const caio = { id: "caio", name: "Caio Teste" };
const recorded: Schemas["PropertyReferralDetailsDto"] = {
  version: 4,
  state: "in_progress",
  referrer: { ...rosa, is_anonymized: false },
  note: "Vizinha da casa.",
  invalid_reason: null,
  recorded_at: "2026-12-10T13:30:00Z",
  recorded_by: "Ana Exemplo",
  registered_on: "2026-11-02",
  is_old: false,
};
const broker = ["customer:read", "customer:write", "property:read", "property:write"];
const refuse = (status: number, message: string, field: string | null, code: string) =>
  HttpResponse.json({ error: { code, field, message } }, { status });

let referral: Schemas["PropertyReferralDto"] | null;
let sent: [string, unknown][];
let reads: number;

const answer = async ({ request }: { request: Request }) => {
  sent.push([`${request.method} ${new URL(request.url).pathname.split("/imovel/")[1]}`, await request.json()]);
  return new HttpResponse(null, { status: 204 });
};

const open = (property: Partial<Shown> = {}, permissions = broker, kind: "individual" | "agency" = "individual") =>
  renderSignedIn(
    <>
      <PropertyReferralSection
        id="indicado-por"
        title="Indicado por"
        property={{ id: "imovel", version: 2, has_referrals: true, ...property }}
      />
      <Toaster />
    </>,
    permissions,
    kind,
    true,
  );
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
const sheet = async (name: string) => within(await screen.findByRole("dialog", { name }));

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  referral = { details: recorded };
  sent = [];
  reads = 0;
  server.use(
    http.get("*/api/properties/imovel/referral", () => {
      reads += 1;
      return HttpResponse.json({ data: referral });
    }),
    http.put("*/api/properties/imovel/referral", answer),
    http.post("*/api/properties/imovel/referral/remove", answer),
    http.put("*/api/properties/imovel/referral/validity", answer),
    http.get("*/api/contacts", ({ request }) => {
      const text = new URL(request.url).searchParams.get("text") ?? "";
      const data = [rosa, caio]
        .filter(({ name }) => name.includes(text))
        .map((person) => ({ ...person, whatsapp: "+5562999990000", profiles: [] }));
      return HttpResponse.json({ data, meta: { page: 1, per_page: 5, total: data.length } });
    }),
  );
});

it("shows and asks nothing while the referrals are off", async () => {
  const { client } = open({ has_referrals: undefined });
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(screen.queryByRole("region", { name: "Indicado por" })).not.toBeInTheDocument();
  expect(reads).toBe(0);
});

it("shows who referred the property, and since when it was registered", async () => {
  open();
  expect(await screen.findByRole("link", { name: "Rosa Exemplo" })).toHaveAttribute("href", "/clientes/rosa");
  expect(screen.getByText("Em andamento")).toBeInTheDocument();
  expect(screen.getByText("Este imóvel já estava cadastrado em 02/11/2026.")).toBeInTheDocument();
});

it("changes who referred with a reason, and says what the history of the property keeps", async () => {
  open();
  await press("Editar indicação");
  const form = await sheet("Indicado por");
  await userEvent.click(form.getByRole("button", { name: "Trocar quem indicou" }));
  await userEvent.type(form.getByRole("searchbox"), "Caio");
  await userEvent.click(await form.findByRole("button", { name: /Caio Teste/ }));
  expect(
    form.getByText("Hoje quem indicou é Rosa Exemplo. O histórico do imóvel guarda quem trocou e quando, sem os nomes."),
  ).toBeInTheDocument();
  await userEvent.type(form.getByLabelText("Motivo da troca"), "Era o Caio.");
  await userEvent.click(form.getAllByRole("button", { name: "Trocar quem indicou" }).at(-1)!);
  expect(await screen.findByText("Indicação salva.")).toBeInTheDocument();
  expect(sent).toEqual([
    ["PUT referral", { referrer_id: "caio", note: "Vizinha da casa.", version: 4, reason: "Era o Caio." }],
  ]);
  expect(reads).toBeGreaterThan(1);
});

it("removes it, marks it as not valid and takes that back, in the words of a property", async () => {
  open();
  await press("Remover indicação");
  const removal = await sheet("Remover indicação");
  expect(
    removal.getByText("O histórico do imóvel guarda quem removeu e quando, sem o nome de quem indicou."),
  ).toBeInTheDocument();
  await userEvent.type(removal.getByLabelText("Motivo"), "Engano.");
  referral = { details: { ...recorded, version: 5, state: "invalid", invalid_reason: "Já era nosso." } };
  await userEvent.click(removal.getByRole("button", { name: "Remover indicação" }));
  expect(await screen.findByText("Já era nosso.")).toBeInTheDocument();
  await press("Voltar a valer");
  const back = await sheet("Voltar a valer");
  expect(back.getByText("A situação volta a vir do imóvel, e o motivo de não valer é apagado.")).toBeInTheDocument();
  await userEvent.click(back.getByRole("button", { name: "Voltar a valer" }));
  expect(await screen.findByText("A indicação voltou a valer.")).toBeInTheDocument();
  expect(sent).toEqual([
    ["POST referral/remove", { version: 4, reason: "Engano." }],
    ["PUT referral/validity", { version: 5, is_valid: true, reason: null }],
  ]);
});

it.each([
  ["Pessoa removida", true],
  ["Cliente que saiu da imobiliária", false],
])("asks for the reason of the removal of %s only when there still is somebody", async (name, is_anonymized) => {
  referral = { details: { ...recorded, note: null, referrer: { id: null, name, is_anonymized } } };
  open();
  await press("Remover indicação");
  const removal = await sheet("Remover indicação");
  expect(removal.queryAllByLabelText("Motivo")).toHaveLength(is_anonymized ? 0 : 1);
  await userEvent.click(removal.getByRole("button", { name: "Remover indicação" }));
  if (is_anonymized) expect(await screen.findByText("Indicação removida.")).toBeInTheDocument();
  else expect(await removal.findByText("Conte o motivo.")).toBeInTheDocument();
  expect(sent).toEqual(is_anonymized ? [["POST referral/remove", { version: 4, reason: "" }]] : []);
});

it("says next to the person that an owner does not refer what is theirs", async () => {
  const text = "Esta pessoa é proprietária do imóvel. Escolha outra.";
  server.use(http.put("*/api/properties/imovel/referral", () => refuse(422, text, "referrer_id", "validation")));
  open();
  await press("Editar indicação");
  const form = await sheet("Indicado por");
  await userEvent.click(form.getByRole("button", { name: "Salvar" }));
  expect(await form.findByText(text)).toBeInTheDocument();
});

const listing: Schemas["PropertyListingDto"] = {
  belongs_to: "captor",
  can_change_captor: false,
  can_edit: true,
  captor: { name: "Bia Inventada" },
  is_captor: false,
  sees_everything: true,
};

it.each([
  ["without the permission to change the property", {}, ["customer:read", "property:read"], "individual"],
  ["in the own property of another broker", { listing }, broker, "agency"],
] as const)("only reads %s", async (_, property, permissions, kind) => {
  open(property, [...permissions], kind);
  expect(await screen.findByRole("link", { name: "Rosa Exemplo" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /indica|válida/i })).not.toBeInTheDocument();
});

it("tells who does not see the referrer only that there is one", async () => {
  referral = { details: null };
  open();
  expect(await screen.findByText("Indicação registrada", { selector: "p" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /indicação|quem indicou/ })).not.toBeInTheDocument();
});
