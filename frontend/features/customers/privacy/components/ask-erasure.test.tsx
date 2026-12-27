import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { AskErasureSheet } from "@/features/customers/shared/components/ask-erasure-sheet";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import type { ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import type { Origin } from "@/features/customers/shared/api/use-ownership";
import { member, renderSignedIn, sendFilesNatively, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { PrivacyActions } from "./privacy-actions";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn() }) }));
vi.mock("@/lib/session", async (original) => ({ ...(await original<object>()), replaceDocument: vi.fn() }));

const owner = ["customer:read", "customer:write", "customer:document", "customer:manage"];
const origin: Origin = { ownership: "broker", owner_id: "caio", assignee_id: "caio", changed_by_others: [], repeated: [] };
const old = { id: "velho", contested_at: "2026-12-01T15:00:00Z" } as ErasureRequest;
const page = (data: unknown[]) => HttpResponse.json({ data, meta: { page: 1, per_page: 20, total: data.length } });
const refuse = (status: number, message: string, field: string | null = null, code = "error") =>
  HttpResponse.json({ error: { code, field, message } }, { status });

let earlier: ErasureRequest[];
let sent: string[];
let kept: Pick<components["schemas"]["AnonymizationPreviewDto"], "rentals" | "erased_rental_files" | "leaving_units" | "kept_property_files" | "kept_property_photos" | "erased_property_authorizations" | "kept_property_authorizations"> &
  Partial<Pick<components["schemas"]["AnonymizationPreviewDto"], "properties">>;
let answer: () => Response;
let contestUntil: string | null;

const open = (
  over: Partial<Origin> | null = {},
  kind: "agency" | "individual" = "agency",
  permissions = owner,
  propertiesEnabled = false,
) =>
  renderSignedIn(
    <>
      <PrivacyActions
        contact={{ id: "bia", name: "Bia Inventada", origin: over && { ...origin, ...over } }}
        mergeWith={undefined}
        onMergeClosed={() => {}}
      />
      <Toaster />
    </>,
    permissions,
    kind,
    propertiesEnabled,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const fill = async () => {
  await userEvent.type(await screen.findByRole("textbox", { name: "Motivo" }), "Pediu por e-mail");
  await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
};

afterEach(() => void toast.dismiss());
beforeEach(async () => {
  await sendFilesNatively();
  Element.prototype.scrollIntoView = vi.fn();
  earlier = [];
  sent = [];
  contestUntil = "2027-01-03";
  kept = { rentals: [], erased_rental_files: [], leaving_units: [], kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [] };
  answer = () => HttpResponse.json({ data: { id: "novo" } }, { status: 201 });
  serveMembers([{ ...member("ana", "Ana Exemplo", true), role: "owner" }, member("caio", "Caio Teste")]);
  server.use(
    http.get("*/api/erasure-requests", ({ request }) => page(request.url.includes("status=open") ? earlier.filter(({ status }) => status === "open") : earlier)),
    http.get("*/api/contacts/:id/anonymize", () =>
      HttpResponse.json({
        data: { contest_until: contestUntil, deals_with_other_people: [{ id: "negocio", property_title: "Casa Exemplo", is_removed: true, has_left: false }], properties: [], ...kept, arrived_from: [] },
      }),
    ),
    http.get("*/api/contacts/:id/erasure-items", () => HttpResponse.json({ data: { properties: [], ...kept } })),
    http.post("*/api/contacts/:id/erasure-requests", async ({ request }) => {
      sent.push(await request.text());
      return answer();
    }),
  );
});

it("lists the files that stay, and the button reads what to do about them", async () => {
  kept = {
    ...kept,
    erased_property_authorizations: [{ ids: ["a"], property_id: "imovel", code: "IM-0002", is_removed: false, has_left: false, count: 1, signed_files: 0 }],
    kept_property_files: [
      { id: "a", property_id: "imovel", code: "IM-0002", is_removed: false, has_left: false, kind: "authorization", file_name: "assinada.pdf" },
    ],
    kept_property_photos: [{ property_id: "imovel", code: "IM-0002", is_removed: false, has_left: false, count: 12 }],
  };
  open({}, "agency", [...owner, "property:read", "property:manage"], true);
  await press("Pedir para apagar");
  const list = await screen.findByRole("list", { name: "Arquivos e fotos que ficam" });
  expect(list).toHaveTextContent("Autorização assinada: assinada.pdf12 fotos");
  expect(screen.getByRole("button", { name: "Enviar pedido" })).toHaveAccessibleDescription(
    /Apaga de vez.*só esta pessoa deu é apagada.*troque antes estes arquivos por uma cópia sem os dados desta pessoa\..*É o que vale hoje\. Pode mudar até o dia em que os dados forem apagados\. Nada é apagado agora/,
  );
});

const house = { id: "i1", code: "IM-0001", title: "Casa", is_removed: false, has_left: false, has_other_owners: false };

it.each<[string, string[], boolean, components["schemas"]["OwnedPropertyDto"][]?]>([
  ["always, to who does not see every property", owner, true],
  ["with the same words when there is a property in the list", owner, true, [house]],
  ["never, to who sees them all", [...owner, "property:read", "property:manage"], false],
])("says that everything of this person only is erased: %s", async (_, permissions, isSaid, properties = []) => {
  kept = { ...kept, properties };
  open({}, "agency", permissions, true);
  await press("Pedir para apagar");
  const send = await screen.findByRole("button", { name: "Enviar pedido" });
  await waitFor(() => expect(send).toHaveAccessibleDescription(/Nada é apagado agora/));
  const text = /Se for aplicado, tudo o que a conta guarda só desta pessoa também é apagado\./;
  if (isSaid) expect(send).toHaveAccessibleDescription(text);
  else expect(screen.queryByText(text)).not.toBeInTheDocument();
});

it("says that the files of rentals are erased, also as the only thing of a property", async () => {
  kept = {
    ...kept,
    erased_rental_files: [
      { id: "f1", property_id: "imovel", code: "IM-0002", is_property_removed: false, has_left: false, kind: "contract", sent_at: "2020-05-10T15:00:00Z" },
    ],
    leaving_units: [],
  };
  open();
  await press("Pedir para apagar");
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Enviar pedido" })).toHaveAccessibleDescription(
      /Estes arquivos são apagados, também para as outras pessoas da locação\..*É o que vale hoje\. Pode mudar até o dia em que os dados forem apagados\. Nada é apagado agora/,
    ),
  );
});

it("asks instead of erasing when someone else brought the customer", async () => {
  open();
  await press("Pedir para apagar");
  expect(screen.queryByRole("button", { name: "Anonimizar", hidden: true })).not.toBeInTheDocument();
  const send = await screen.findByRole("button", { name: "Enviar pedido" });
  await waitFor(() =>
    expect(send).toHaveAccessibleDescription(
      /Apaga de vez:.*Nada é apagado agora\. Caio Teste, que trouxe o cliente, recebe um aviso e pode contestar até o fim do dia 03\/01\/2027/,
    ),
  );
  expect(screen.getByText("Casa Exemplo")).toBeInTheDocument();
  // Nothing about properties to speak of.
  expect(screen.queryByText(/É o que vale hoje/)).not.toBeInTheDocument();
  expect(send).not.toHaveAccessibleDescription(/É o que vale hoje/);
  await userEvent.click(send);
  expect(await screen.findByText("Diga por que os dados serão apagados.")).toBeInTheDocument();
  expect(sent).toEqual([]);
  await fill();
  await userEvent.click(send);
  expect(await screen.findByText("Pedido enviado. Nada foi apagado ainda.")).toBeInTheDocument();
  expect(sent[0]).toContain("Pediu por e-mail");
  expect(sent[0]).not.toMatch(/name="(file|block|document_id)"/);
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
});

it.each([
  ["the reader brought the customer", { owner_id: "ana" }, "agency"],
  ["the customer is of the agency", { owner_id: null, ownership: "agency" }, "agency"],
  ["the account is individual", null, "individual"],
] as const)("keeps Anonimizar when %s", async (_, over, kind) => {
  open(over, kind);
  expect(await screen.findByRole("button", { name: "Anonimizar" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Pedir para apagar" })).not.toBeInTheDocument();
});

it("keeps Anonimizar when the page cannot know who reads", async () => {
  server.use(http.get("*/api/members", () => refuse(500, "Não deu.")));
  open({ owner_id: "ana" });
  expect(await screen.findByRole("button", { name: "Anonimizar" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Pedir para apagar" })).not.toBeInTheDocument();
});

it("does not say that it failed when the answer is lost behind a discarded sheet", async () => {
  let lose = () => {};
  server.use(
    http.post("*/api/contacts/:id/erasure-requests", async () => {
      await new Promise<void>((resolve) => (lose = resolve));
      return HttpResponse.error();
    }),
  );
  open();
  await press("Pedir para apagar");
  await fill();
  await press("Enviar pedido");
  await press("Cancelar");
  await press("Descartar");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  lose();
  expect(await screen.findByText(/Não deu para confirmar se o pedido foi enviado. Confira na ficha/)).toBeInTheDocument();
  expect(screen.queryByText(/falhou depois que você fechou/)).not.toBeInTheDocument();
});

it("offers no second request for the whole customer, and does for one after an item", async () => {
  earlier = [{ ...old, status: "open", block: "rg" }];
  const { unmount } = open();
  expect(await screen.findByRole("button", { name: "Pedir para apagar" })).toBeInTheDocument();
  unmount();
  earlier = [{ ...old, status: "open" }];
  open();
  await waitFor(() => expect(screen.queryByRole("button", { name: "Pedir para apagar" })).not.toBeInTheDocument());
});

it("offers the request when an old page still offers to anonymize", async () => {
  server.use(
    http.post("*/api/contacts/:id/anonymize", () => refuse(409, "Este cliente foi trazido por outra pessoa.", null, "refused")),
  );
  open({ owner_id: null });
  await press("Anonimizar");
  await userEvent.type(await screen.findByLabelText("Digite Bia Inventada para confirmar"), "Bia Inventada");
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Anonimizar" }));
  expect(await screen.findByText("Este cliente foi trazido por outra pessoa.")).toBeInTheDocument();
  await press("Pedir para apagar");
  expect(await screen.findByRole("dialog", { name: "Pedir para apagar dados" })).toBeInTheDocument();
});

it.each(["fallen", "cancelled"] as const)("requires the document after a contested request that was %s", async (status) => {
  earlier = [{ ...old, status }];
  open();
  await press("Pedir para apagar");
  await fill();
  expect(await screen.findByText(/O pedido anterior terminou sem apagar/)).toBeInTheDocument();
  await press("Enviar pedido");
  expect(await screen.findByText("Escolha o arquivo.")).toBeInTheDocument();
  expect(sent).toEqual([]);
  const send = screen.getByRole("button", { name: "Enviar pedido" });
  expect(send).toHaveAccessibleDescription(/Se não houver contestação, os dados são apagados depois dessa data/);
  await userEvent.upload(screen.getByLabelText("Arquivo"), new File(["%PDF"], "pedido.pdf", { type: "application/pdf" }));
  expect(send).toHaveAccessibleDescription(/apagados depois dessa data, mesmo se houver contestação. Não dá para desfazer/);
  expect(send).not.toHaveAccessibleDescription(/Se não houver contestação/);
  await press("Enviar pedido");
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(sent[0]).toContain('name="file"');
});

it("asks for the document when the API says that it is missing, and keeps the reason", async () => {
  open();
  await press("Pedir para apagar");
  await fill();
  answer = () => {
    earlier = [{ ...old, status: "fallen" }];
    return refuse(409, "Anexe o pedido escrito da pessoa para pedir de novo.", null, "refused");
  };
  await press("Enviar pedido");
  expect(await screen.findByText("Anexe o pedido escrito da pessoa para pedir de novo.")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("button", { name: /escolher arquivo/ })).toHaveFocus());
  expect(screen.getByRole("textbox", { name: "Motivo" })).toHaveValue("Pediu por e-mail");
  expect(screen.getByLabelText("Senha atual")).toHaveValue("");
});

it.each([
  ["a closed deal", false, /negócio fechado em 22\/12\/2026.*até 22\/12\/2031/],
  ["a rental that ended", true, /locação encerrada em 22\/12\/2026.*até 22\/12\/2031/],
])("says until when %s keeps the data, and that nothing was asked", async (_, of_rental, text) => {
  answer = () => HttpResponse.json({ data: { closed_on: "2026-12-22", allowed_on: "2031-12-22", of_rental } });
  open();
  await press("Pedir para apagar");
  await fill();
  await press("Enviar pedido");
  expect(await screen.findByRole("heading", { name: "Nada foi pedido" })).toHaveFocus();
  expect(screen.getByText(text)).toBeInTheDocument();
});

it("puts a wrong password on its field, and does not promise what it cannot confirm", async () => {
  answer = () => refuse(422, "Senha incorreta.", "current_password");
  contestUntil = null;
  open();
  await press("Pedir para apagar");
  await fill();
  expect(screen.getByText(/tem um prazo para contestar. A data aparece assim que você enviar/)).toBeInTheDocument();
  await press("Enviar pedido");
  expect(await screen.findByText("Senha incorreta.")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByLabelText("Senha atual")).toHaveFocus());
  answer = () => HttpResponse.error();
  await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
  await press("Enviar pedido");
  expect(await screen.findByText(/Não deu para confirmar se o pedido foi enviado/)).toBeInTheDocument();
});

it("clears only the password when the terms changed, and says so on its field", async () => {
  answer = () => refuse(403, "Erro", null, "terms_outdated");
  open();
  await press("Pedir para apagar");
  await fill();
  const reason = (screen.getByLabelText("Motivo") as HTMLTextAreaElement).value;
  await press("Enviar pedido");
  expect(await screen.findByText("Nada foi salvo.")).toBeInTheDocument();
  expect(screen.getByLabelText("Senha atual")).toHaveValue("");
  expect(screen.getByText("Digite a senha de novo.")).toBeInTheDocument();
  expect(screen.getByLabelText("Motivo")).toHaveValue(reason);
});

it.each([
  [403, "forbidden", "Acesso não permitido"],
  [404, "not_found", "Não encontramos este cliente"],
])("takes the form away when the preview is refused with the page in sight, %i", async (status, code, title) => {
  open();
  await press("Pedir para apagar");
  await fill();
  server.use(http.get("*/api/contacts/:id/anonymize", () => refuse(status, "x", null, code)));
  act(() => void window.dispatchEvent(new Event("visibilitychange")));
  expect(await screen.findByRole("heading", { name: title })).toHaveFocus();
  expect(screen.queryByRole("textbox", { name: "Motivo" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Tentar novamente" })).not.toBeInTheDocument();
  expect(await screen.findByText("O que você digitou não foi salvo.")).toBeInTheDocument();
});

it.each([
  ["what is erased of the customer", null, 0],
  ["the term", "2027-01-09", 1],
])("of a single item, says only that the term changed: %s", async (_, term, notices) => {
  const control = { sheet: { open: true, onOpenChange: vi.fn() }, landOn: vi.fn() } as unknown as SheetControl;
  const item = { target: { kind: "document" } as never, name: "CPF" };
  renderSignedIn(<AskErasureSheet contact={{ id: "bia", name: "Bia Inventada" }} item={item} control={control} />, owner, "agency");
  await screen.findByRole("textbox", { name: "Motivo" });
  let reads = 0;
  server.use(
    http.get("*/api/contacts/:id/anonymize", () => {
      reads += 1;
      return HttpResponse.json({ data: { contest_until: term ?? contestUntil, deals_with_other_people: [], properties: [], ...kept, arrived_from: [] } });
    }),
  );
  act(() => void window.dispatchEvent(new Event("visibilitychange")));
  await waitFor(() => expect(reads).toBe(1));
  await screen.findByText(term ? /09\/01\/2027/ : /03\/01\/2027/);
  await act(async () => {});
  expect(screen.queryAllByText("Mudou o prazo ou o que será apagado. Confira antes de enviar.")).toHaveLength(notices);
});

it.each([
  ["other records of the same person", { same_person: [{ id: "outra", name: "Bia I." }], arrived_from: [{ departure_id: "saida", contact_id: "la" }] }, 0],
  ["a deal with other people", { deals_with_other_people: [] }, 1],
])("of the whole customer, says that something changed only when the sheet shows it: %s", async (_, change, notices) => {
  open();
  await press("Pedir para apagar");
  await fill();
  let reads = 0;
  const before = { contest_until: contestUntil, deals_with_other_people: [{ id: "negocio", property_title: "Casa Exemplo", is_removed: true, has_left: false }], properties: [], ...kept, arrived_from: [] };
  server.use(
    http.get("*/api/contacts/:id/anonymize", () => {
      reads += 1;
      return HttpResponse.json({ data: { ...before, ...change } });
    }),
  );
  act(() => void window.dispatchEvent(new Event("visibilitychange")));
  await waitFor(() => expect(reads).toBe(1));
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  expect(screen.queryAllByText("Mudou o prazo ou o que será apagado. Confira antes de enviar.")).toHaveLength(notices);
  expect(screen.getByLabelText("Senha atual")).toHaveValue(notices ? "" : "senha inventada");
  expect(screen.getByRole("textbox", { name: "Motivo" })).toHaveValue("Pediu por e-mail");
});

const idsOf = (form: string, name: string) =>
  [...form.matchAll(new RegExp(` name="${name}"\\r\\n\\r\\n([^\\r]*)`, "g"))].map(([, value]) => value);
const changedOnSending = "O que será apagado mudou. Confira a lista e confirme de novo.";
const conflict = () => refuse(409, "Mudou.", null, "conflict");
const leaving = (): typeof kept => ({
  ...kept,
  properties: [house, { ...house, id: "i2", is_removed: true }, { ...house, id: "i3", has_other_owners: true }],
  erased_property_authorizations: [
    { ids: ["a1", "a2"], property_id: "i1", code: "IM-0001", is_removed: false, has_left: false, count: 2, signed_files: 0 },
    { ids: ["a3"], property_id: "i4", code: "IM-0004", is_removed: false, has_left: false, count: 1, signed_files: 0 },
  ],
  erased_rental_files: [
    { id: "f1", property_id: "i1", code: "IM-0001", is_property_removed: false, has_left: false, kind: "contract", sent_at: "2020-05-10T15:00:00Z" },
  ],
  leaving_units: [],
});

it.each([
  [403, "forbidden", "Acesso não permitido"],
  [404, "not_found", "Não encontramos este cliente"],
])("says once that the reason was lost when the reading after a conflict is refused, %i", async (status, code, title) => {
  open();
  await press("Pedir para apagar");
  await fill();
  answer = () => {
    server.use(http.get("*/api/contacts/:id/anonymize", () => refuse(status, "x", null, code)));
    return conflict();
  };
  await press("Enviar pedido");
  expect(await screen.findByRole("heading", { name: title })).toBeInTheDocument();
  expect(await screen.findByText("O que você digitou não foi salvo.")).toBeInTheDocument();
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  expect(screen.getAllByText("O que você digitou não foi salvo.")).toHaveLength(1);
});

it("sends what leaves of the properties, one field for each, and never what stays", async () => {
  kept = leaving();
  open();
  await press("Pedir para apagar");
  await fill();
  await press("Enviar pedido");
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(idsOf(sent[0], "erased_property_ids")).toEqual(["i1", "i2"]);
  expect(idsOf(sent[0], "erased_authorization_ids")).toEqual(["a1", "a2", "a3"]);
  expect(idsOf(sent[0], "erased_rental_file_ids")).toEqual(["f1"]);
});

it("reads again when something else would leave, and sends the new list only after another click", async () => {
  kept = { ...kept, properties: [house] };
  open();
  await press("Pedir para apagar");
  await fill();
  for (const id of ["i2", "i3"]) {
    answer = () => {
      kept = { ...kept, properties: [...(kept.properties ?? []), { ...house, id, code: id, title: "Outra" }] };
      return conflict();
    };
    await userEvent.type(screen.getByLabelText("Senha atual"), "x");
    await press("Enviar pedido");
    expect(await screen.findByText(`${id}, Outra`)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText(changedOnSending).closest("[tabindex='-1']")).toHaveFocus());
    expect(screen.queryByText(/Mudou o prazo/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("Senha atual")).toHaveValue("");
    expect(screen.getByRole("textbox", { name: "Motivo" })).toHaveValue("Pediu por e-mail");
  }
  expect(sent).toHaveLength(2);
  expect(idsOf(sent[1], "erased_property_ids")).toEqual(["i1", "i2"]);
  answer = () => HttpResponse.json({ data: { id: "novo" } }, { status: 201 });
  await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
  await press("Enviar pedido");
  await waitFor(() => expect(sent).toHaveLength(3));
  expect(idsOf(sent[2], "erased_property_ids")).toEqual(["i1", "i2", "i3"]);
});

it("says that the new list did not load, and keeps the one on the screen", async () => {
  kept = { ...kept, properties: [house] };
  open();
  await press("Pedir para apagar");
  await fill();
  answer = () => {
    server.use(http.get("*/api/contacts/:id/erasure-items", () => refuse(422, "x")));
    return conflict();
  };
  await press("Enviar pedido");
  expect(await screen.findByText(/O que será apagado mudou. Não foi possível carregar a lista nova/)).toBeInTheDocument();
  expect(screen.getByText("IM-0001, Casa")).toBeInTheDocument();
  expect(sent).toHaveLength(1);
});

it("of a single item, neither reads nor sends the lists", async () => {
  kept = leaving();
  const read = vi.fn(() => HttpResponse.json({ data: { properties: [], ...kept } }));
  server.use(http.get("*/api/contacts/:id/erasure-items", read));
  const control = { sheet: { open: true, onOpenChange: vi.fn() }, landOn: vi.fn() } as unknown as SheetControl;
  const item = { target: { block: "rg" } as const, name: "RG" };
  renderSignedIn(<AskErasureSheet contact={{ id: "bia", name: "Bia Inventada" }} item={item} control={control} />, owner, "agency");
  await fill();
  await press("Enviar pedido");
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(sent[0]).not.toContain("erased_");
  expect(read).not.toHaveBeenCalled();
});
