import type { QueryClient } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { Activity, useState } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { departed, forgetHere } from "@/features/customers/shared/api/erasure";
import { pageHasToGo } from "@/components/shared/hold-browser";
import { useLeaveGuard } from "@/components/shared/leave-dialog";
import { Toaster } from "@/components/ui/sonner";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { server } from "@/test/server";
import { RecoveryCodes } from "@/features/security/components/recovery-codes";
import { useComparison, type Contact, type DifferentField } from "../api/use-privacy";
import { AnonymizeSheet } from "./anonymize-sheet";
import { ErasureWatch } from "./erasure-watch";
import { mergeRows } from "./merge-rows";
import { PrivacyActions } from "./privacy-actions";

const { replaceDocument, route } = vi.hoisted(() => ({ replaceDocument: vi.fn(), route: { path: "/" } }));
vi.mock("next/navigation", () => ({ usePathname: () => route.path }));
vi.mock("@/lib/session", async (original) => ({ ...(await original<object>()), replaceDocument }));

const owner = ["customer:read", "customer:write", "customer:document", "customer:manage"];
const bia: Contact = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 3,
  contact_type: "person",
  name: "Bia Inventada",
  whatsapp: "+5562999990000",
  email: "bia@exemplo.com",
  document: { type: "cpf", ending: "25" },
  profiles: ["buyer"],
  labels: [],
  source: "ad",
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  notes: "Gosta de varanda.",
};
const beatriz: Contact = {
  ...bia,
  id: "0193e0a0-0000-7000-8000-0000000000b2",
  version: 7,
  name: "Beatriz Inventada",
  whatsapp: "+5562988880000",
  email: null,
  document: null,
  profession: "Arquiteta",
  notes: "Prefere casa.",
};
const deal = { id: "0193e0a0-0000-7000-8000-0000000000d1", property_title: "Apartamento Exemplo" };
const refuse = (status: number, error: object = {}, headers = {}) =>
  HttpResponse.json({ error: { code: "error", field: null, message: "Erro", ...error } }, { status, headers });
const page = (data: unknown[], total = data.length) =>
  HttpResponse.json({ data, meta: { page: 1, per_page: 20, total } });

let people: Record<string, Contact>;
let sent: unknown[];
let different: DifferentField[];
let preview: components["schemas"]["SharedDealDto"][];
let owned: components["schemas"]["OwnedPropertyDto"][];
let arrivedFrom: { departure_id: string; contact_id: string }[];
let rentals: components["schemas"]["AnonymizationPreviewDto"]["rentals"];
let rentalFiles: components["schemas"]["AnonymizationPreviewDto"]["erased_rental_files"];
let leavingUnits: components["schemas"]["AnonymizationPreviewDto"]["leaving_units"];
let onTheWay: Pick<components["schemas"]["AnonymizationPreviewDto"], "erases_waiting_files" | "kept_until" | "waits_for_rental">;
let rentalMoney: components["schemas"]["AnonymizationPreviewDto"]["rentals_with_money"];
let keptOfProperties: Pick<
  components["schemas"]["AnonymizationPreviewDto"],
  "kept_property_files" | "kept_property_photos" | "erased_property_authorizations" | "kept_property_authorizations"
>;

function Actions({ start }: { start?: Person }) {
  const [mergeWith, setMergeWith] = useState(start);
  return <PrivacyActions contact={bia} mergeWith={mergeWith} onMergeClosed={() => setMergeWith(undefined)} />;
}

const open = (start?: Person, kind?: "individual" | "agency", withProperties = false, matchesProperties?: boolean) =>
  renderSignedIn(
    <>
      <ErasureWatch>
        <Actions start={start} />
      </ErasureWatch>
      <Toaster />
    </>,
    withProperties ? [...owner, "property:read"] : owner,
    kind,
    withProperties,
    false,
    false,
    undefined,
    undefined,
    false,
    false,
    matchesProperties,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));

function hold() {
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  return { held, release: () => release() };
}

afterEach(() => document.documentElement.removeAttribute(pageHasToGo));
afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  replaceDocument.mockReset();
  route.path = "/";
  people = { [bia.id]: bia, [beatriz.id]: beatriz };
  sent = [];
  different = [];
  preview = [];
  owned = [];
  arrivedFrom = [];
  rentals = [];
  rentalFiles = [];
  leavingUnits = [];
  onTheWay = { erases_waiting_files: false, kept_until: null, waits_for_rental: false };
  rentalMoney = [];
  keptOfProperties = { kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [] };
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: "pessoa-ana", workspace: { id: "conta" } } })),
    http.get("*/api/contacts", () => page([bia, beatriz])),
    http.get("*/api/contacts/:id", ({ params }) => {
      const contact = people[String(params.id)];
      return contact ? HttpResponse.json({ data: contact }) : refuse(404);
    }),
    http.get("*/api/deals", ({ request }) => page([], request.url.includes(bia.id) ? 2 : 1)),
    http.get("*/api/contact-documents", () => HttpResponse.json({ data: [] })),
    http.post("*/api/contacts/:id/merge-comparison", () => HttpResponse.json({ data: { different } })),
    http.post("*/api/contacts/:id/merge", async ({ request, params }) => {
      sent.push([params.id, await request.json()]);
      return HttpResponse.json({ data: { id: params.id, version: 9 } });
    }),
    http.get("*/api/contacts/:id/anonymize", () =>
      HttpResponse.json({ data: { rentals, erased_rental_files: rentalFiles, leaving_units: leavingUnits, rentals_with_money: rentalMoney, deals_with_other_people: preview, properties: owned, ...keptOfProperties, ...onTheWay, arrived_from: arrivedFrom } }),
    ),
    http.post("*/api/contacts/:id/anonymize", async ({ request }) => {
      sent.push(await request.json());
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

describe("what a merge keeps", () => {
  const outcome = (kept: Partial<Contact>, discarded: Partial<Contact>, label: string, different?: DifferentField[]) => {
    const row = mergeRows({ ...bia, ...kept }, { ...bia, ...discarded }, different).find((row) => row.label === label);
    if (!row) return undefined;
    const { container, unmount } = renderSignedIn(
      <>
        <p>{row.value}</p>
        <p>{row.outcome}</p>
      </>,
    );
    const texts = [...container.querySelectorAll("p")].map(({ textContent }) => textContent);
    unmount();
    return texts;
  };

  it("fills what is empty, and says what is lost", () => {
    expect(outcome({ profession: null }, { profession: "Arquiteta" }, "Profissão")).toEqual([
      "Arquiteta",
      "Vem do outro cadastro",
    ]);
    expect(outcome({ email: "a@exemplo.com" }, { email: null }, "E-mail")).toEqual(["a@exemplo.com", "Fica como está"]);
    expect(outcome({ notes: "Fica" }, { notes: "Sai" }, "Anotações")).toEqual(["Fica", "Será descartado: Sai"]);
    expect(outcome({ profession: null }, { profession: null }, "Profissão")).toBeUndefined();
  });

  it("completes an address only when no line differs, as the API does", () => {
    expect(outcome({ street: "Rua A", city: "Goiânia" }, { street: "Rua A", number: "10" }, "Endereço")).toEqual([
      "Rua A, 10, Goiânia",
      "Completado com o outro cadastro",
    ]);
    expect(outcome({ street: "Rua A" }, { street: "Rua B", number: "10" }, "Endereço")).toEqual([
      "Rua A",
      "Será descartado: Rua B, 10",
    ]);
  });

  it("never mixes two RGs, and warns about two CPFs", () => {
    expect(outcome({ rg: { ending: "67" } }, { rg: { ending: "11" }, rg_issuer: "SSP-GO" }, "RG")?.[1]).toMatch(
      /^Será descartado: .*11 · SSP-GO$/,
    );
    expect(outcome({}, { document: { type: "cpf", ending: "30" } }, "CPF ou CNPJ")?.[1]).toMatch(
      /É diferente no outro cadastro.*30.*não dá para unir/,
    );
  });
});

describe("documents that look the same", () => {
  const rows = (kept: Partial<Contact>, discarded: Partial<Contact>, different?: DifferentField[]) =>
    mergeRows({ ...bia, ...kept }, { ...bia, ...discarded }, different);

  it.each([
    ["the same ending", { ending: "67" }, null, "Será descartado: RG diferente, com o mesmo final"],
    ["too short for an ending", {}, null, "Será descartado: RG diferente"],
    ["the issuer only in the other", { ending: "67" }, "SSP-GO", "Será descartado: RG diferente, com o mesmo final · SSP-GO"],
  ])("says that another RG is lost: %s", (_, rg, rg_issuer, outcome) => {
    const row = rows({ rg }, { rg, rg_issuer }, ["rg"]).find(({ label }) => label === "RG");
    expect(row).toMatchObject({ outcome, isLost: true });
  });

  it("completes the issuer when the RG is the same", () => {
    const rg = { ending: "67" };
    const row = rows({ rg }, { rg, rg_issuer: "SSP-GO" }, []).find(({ label }) => label === "RG");
    expect(row).toMatchObject({ outcome: "Completado com o outro cadastro", isLost: false });
  });

  it.each([null, "SSP-GO"])("does not say that the RG stays when nobody compared it, issuer %s", (rg_issuer) => {
    const rg = { ending: "67" };
    const row = rows({ rg }, { rg, rg_issuer }).find(({ label }) => label === "RG");
    const outcome =
      "Só comparamos o final. Se os números forem diferentes, o do outro cadastro será descartado.";
    expect(row).toMatchObject({ outcome, isLost: true });
  });

  it("warns that another CPF does not merge", () => {
    const unknown = rows({}, {}).find(({ label }) => label === "CPF ou CNPJ");
    expect(unknown?.outcome).toBe("Só comparamos o final. Se os números forem diferentes, não dá para unir.");
    const row = rows({}, {}, ["document"]).find(({ label }) => label === "CPF ou CNPJ");
    expect(row?.outcome).toBe("É diferente no outro cadastro, com o mesmo final. Assim não dá para unir.");
  });
});

describe("merging", () => {
  async function toResult() {
    await press("Unir com outro cadastro");
    await userEvent.type(await screen.findByRole("searchbox"), "inventada");
    const found = await screen.findByRole("list", { name: "Clientes encontrados" });
    expect(within(found).getAllByRole("button")).toHaveLength(1);
    await userEvent.click(within(found).getByRole("button", { name: /Beatriz/ }));
    await screen.findByRole("region", { name: "Resultado" });
  }
  const confirm = async () => {
    await press("Unir cadastros");
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Unir cadastros" }));
  };

  it("does not join while the question leaves after Cancelar", async () => {
    holdLeavingSheets();
    open();
    await toResult();
    await press("Unir cadastros");
    const question = within(await screen.findByRole("alertdialog"));
    await userEvent.click(question.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(question.getByRole("button", { name: "Unir cadastros" }));
    expect(screen.queryByText("Unindo…")).not.toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it.each([
    [true, "says before and in the question what happens to the referrals"],
    [false, "says nothing of referrals while they are off"],
  ])("with referrals %s, %s", async (has_referrals) => {
    people = { [bia.id]: { ...bia, has_referrals }, [beatriz.id]: { ...beatriz, has_referrals } };
    open();
    await toResult();
    const text = "Se um indicou o outro, essa indicação é apagada.";
    const says = (element: HTMLElement) => element.textContent?.includes(text);
    expect(says(screen.getByRole("region", { name: "Resultado" }))).toBe(has_referrals);
    await press("Unir cadastros");
    expect(says(await screen.findByRole("alertdialog"))).toBe(has_referrals);
  });

  it.each([true, false])("says of the properties that one referred of the other only to who reads them: %s", async (readsProperties) => {
    people = { [bia.id]: { ...bia, has_referrals: true }, [beatriz.id]: { ...beatriz, has_referrals: true } };
    open(undefined, undefined, readsProperties);
    await toResult();
    const text = /Se um indicou um imóvel do outro, essa indicação também é apagada\./;
    expect(within(screen.getByRole("region", { name: "Resultado" })).queryAllByText(text)).toHaveLength(readsProperties ? 1 : 0);
  });

  it.each([
    [true, "says before and in the question which search stays"],
    [false, "says nothing of a search while it is off"],
  ])("with the match with properties %s, %s", async (isOn) => {
    open(undefined, undefined, true, isOn || undefined);
    await toResult();
    const text = "Se os dois tiverem o que procuram preenchido, fica o do cadastro mantido.";
    const says = (element: HTMLElement) => Boolean(element.textContent?.includes(text));
    expect(says(screen.getByRole("region", { name: "Resultado" }))).toBe(isOn);
    await press("Unir cadastros");
    expect(says(await screen.findByRole("alertdialog"))).toBe(isOn);
  });

  it("shows who stays, sends the versions that were shown and reloads the page", async () => {
    const members = vi.fn();
    server.use(http.get("*/api/members", () => void members()));
    open();
    await toResult();
    expect(screen.getByRole("heading", { name: "Qual cadastro fica?" })).toHaveFocus();
    expect(screen.getByRole("radio", { name: /Bia/ })).toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: /Beatriz/ }));
    expect(screen.getByText("Resultado atualizado.")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Resultado" })).toHaveTextContent(
      "Fica o outro cadastro, de Beatriz Inventada, (62) 98888-0000. O cadastro atual, de Bia Inventada, (62) 99999-0000, será descartado.",
    );
    await press("Unir cadastros");
    expect(await screen.findByRole("alertdialog")).toHaveAccessibleDescription(/Não dá para desfazer/);
    expect(sent).toEqual([]);
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Unir cadastros" }));
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith(`/clientes/${beatriz.id}`, "Cadastros unidos."));
    expect(sent).toEqual([[beatriz.id, { version: 7, other_id: bia.id, other_version: 3 }]]);
    expect(members).not.toHaveBeenCalled();
  });

  describe("when the person in charge of the discarded one changes", () => {
    const inCharge = (assignee_id: string | null, owner_id: string | null = null) => ({
      origin: { ownership: owner_id ? ("broker" as const) : ("agency" as const), owner_id, assignee_id, changed_by_others: [] },
    });
    const caio = member("caio", "Caio Teste");
    const notice = /deixa(r)? de ver este cliente/;
    const compare = async (kept: Partial<Contact>, discarded: Partial<Contact>) => {
      people = { [bia.id]: { ...bia, ...kept }, [beatriz.id]: { ...beatriz, ...discarded } };
      open();
      await toResult();
    };

    it("says who stops seeing the customer, before and in the confirmation", async () => {
      serveMembers([caio, member("davi", "Davi Teste")]);
      await compare(inCharge("davi"), inCharge("caio"));
      const text = "Caio Teste, responsável pelo cadastro descartado, deixa de ver este cliente.";
      const result = screen.getByRole("region", { name: "Resultado" });
      await waitFor(() => expect(result).toHaveTextContent(text));
      await userEvent.click(screen.getByRole("radio", { name: /Beatriz/ }));
      expect(result).toHaveTextContent("Davi Teste, responsável pelo cadastro descartado");
      await userEvent.click(screen.getByRole("radio", { name: /Bia/ }));
      await press("Unir cadastros");
      const dialog = await screen.findByRole("alertdialog");
      expect(dialog).toHaveAccessibleDescription(new RegExp(`${text} Não dá para desfazer`));
    });

    it("warns without the name when the members cannot be read", async () => {
      server.use(http.get("*/api/members", () => refuse(500)));
      await compare(inCharge("davi"), inCharge("caio"));
      expect(screen.getByRole("region", { name: "Resultado" })).toHaveTextContent(
        "A pessoa responsável pelo cadastro descartado pode deixar de ver este cliente. Nesse caso, continua vendo",
      );
    });

    it("shows the result only when it knows who loses access", async () => {
      const { held, release } = hold();
      server.use(
        http.get("*/api/members", async () => {
          await held;
          return page([caio]);
        }),
      );
      people = { [bia.id]: { ...bia, ...inCharge("davi") }, [beatriz.id]: { ...beatriz, ...inCharge("caio") } };
      const { client } = open(beatriz);
      const compared = ["customers", "merge-comparison", bia.id, beatriz.id];
      await waitFor(() => expect(client.getQueryData(compared)).toBeDefined());
      expect(screen.queryByRole("region", { name: "Resultado" })).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Unir cadastros" })).not.toBeInTheDocument();
      release();
      expect(await screen.findByRole("region", { name: "Resultado" })).toHaveTextContent("Caio Teste, responsável");
    });

    it.each([
      ["an individual account", {}, {}, caio],
      ["the one that stays has nobody and inherits", inCharge(null), inCharge("caio"), caio],
      ["it is the same person", inCharge("caio"), inCharge("caio"), caio],
      ["they brought the customer", inCharge("davi", "caio"), inCharge("caio", "caio"), caio],
      ["they see everything as admin", inCharge("davi"), inCharge("caio"), { ...caio, role: "admin" as const }],
      ["they see everything as owner", inCharge("davi"), inCharge("caio"), { ...caio, role: "owner" as const }],
    ])("says nothing when nobody loses access: %s", async (_, kept, discarded, person) => {
      serveMembers([person, member("davi", "Davi Teste")]);
      await compare(kept, discarded);
      await waitFor(() => expect(screen.queryByText(notice)).not.toBeInTheDocument());
    });
  });

  it("refuses two origins before asking", async () => {
    serveMembers([member("caio", "Caio Teste")]);
    const from = (owner_id: string | null) => ({
      origin: { ownership: owner_id ? ("broker" as const) : ("agency" as const), owner_id, changed_by_others: [] },
    });
    people = { [bia.id]: { ...bia, ...from("caio") }, [beatriz.id]: { ...beatriz, ...from(null) } };
    const asked = vi.fn();
    server.use(http.post("*/api/contacts/:id/merge-comparison", () => void asked()));
    open(beatriz, "agency");
    const title = "Estes cadastros têm origens diferentes e não podem ser unidos.";
    expect(await screen.findByRole("heading", { name: title })).toHaveFocus();
    expect(await screen.findByText("Bia Inventada: trazido por Caio Teste.")).toBeInTheDocument();
    expect(screen.getByText("Beatriz Inventada: da imobiliária.")).toBeInTheDocument();
    expect(asked).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Unir cadastros" })).not.toBeInTheDocument();
    await press("Voltar");
    expect(screen.getByRole("heading", { name: "Quem é a mesma pessoa?" })).toHaveFocus();
  });

  it.each([
    "Unir apagaria um dado preenchido por quem trouxe o cliente. Só essa pessoa pode unir estes cadastros.",
    "Unir deixaria a mesma pessoa como proprietário e inquilino do imóvel IM-0042. Corrija a locação antes.",
    "Estes cadastros não podem ser unidos agora. Fale com o titular ou um administrador.",
  ])("says why the API refused, and keeps the choice: %s", async (message) => {
    server.use(http.post("*/api/contacts/:id/merge", () => refuse(409, { code: "refused", message })));
    open(beatriz);
    await userEvent.click(await screen.findByRole("radio", { name: /Beatriz/ }));
    await press("Unir cadastros");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Unir cadastros" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.queryByText(/Um dos cadastros mudou/)).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Beatriz/ })).toBeChecked();
  });

  it("tells the two apart when the name and the WhatsApp are the same", async () => {
    people[beatriz.id] = { ...beatriz, name: bia.name, whatsapp: bia.whatsapp };
    open(beatriz);
    const same = "de Bia Inventada, (62) 99999-0000";
    const result = await screen.findByRole("region", { name: "Resultado" });
    expect(result).toHaveTextContent(`Fica o cadastro atual, ${same}. O outro cadastro, ${same}, será descartado.`);
    const ask = async () => {
      await press("Unir cadastros");
      return screen.findByRole("alertdialog", { name: "Unir os dois cadastros?" });
    };
    expect(await ask()).toHaveAccessibleDescription(
      `Fica o cadastro atual, ${same}, bia@exemplo.com, 2 negócios. O outro cadastro, ${same}, 1 negócio, deixa de existir como cadastro separado. Não dá para desfazer.`,
    );
    await press("Cancelar");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("radio", { name: /Outro cadastro|Bia/, description: /Outro cadastro/ }));
    expect(result).toHaveTextContent(`Fica o outro cadastro, ${same}. O cadastro atual, ${same}, será descartado.`);
    expect(await ask()).toHaveAccessibleDescription(/^Fica o outro cadastro, .* O cadastro atual, .*2 negócios, deixa/);
  });

  it("keeps the choice when going back", async () => {
    open(beatriz);
    await userEvent.click(await screen.findByRole("radio", { name: /Beatriz/ }));
    await press("Voltar");
    expect(screen.getByRole("heading", { name: "Quem é a mesma pessoa?" })).toHaveFocus();
    await press("Continuar");
    expect(await screen.findByRole("radio", { name: /Beatriz/ })).toBeChecked();
  });

  it("asks for the other record before going on", async () => {
    open();
    await press("Unir com outro cadastro");
    await press("Continuar");
    expect(await screen.findByText("Escolha o outro cadastro.")).toBeInTheDocument();
    expect(screen.getByRole("searchbox")).toHaveFocus();
  });

  it("compares again when one of them changed", async () => {
    server.use(
      http.post(
        "*/api/contacts/:id/merge",
        () => {
          people[beatriz.id] = { ...beatriz, version: 8, profession: "Engenheira" };
          return refuse(409, { code: "conflict" });
        },
        { once: true },
      ),
    );
    open(beatriz);
    await screen.findByText("Arquiteta");
    await confirm();
    expect(await screen.findByText("Um dos cadastros mudou. Confira o resultado de novo.")).toBeInTheDocument();
    expect(screen.getByText("Engenheira")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await confirm();
    await waitFor(() => expect(sent).toEqual([[bia.id, { version: 3, other_id: beatriz.id, other_version: 8 }]]));
  });

  it("says that both are still there when the answer is lost, and compares them again", async () => {
    server.use(
      http.post(
        "*/api/contacts/:id/merge",
        () => {
          people[beatriz.id] = { ...beatriz, version: 8, profession: "Engenheira" };
          return refuse(500);
        },
        { once: true },
      ),
    );
    open(beatriz);
    await screen.findByText("Arquiteta");
    await confirm();
    expect(
      await screen.findByText(
        "Não deu para confirmar se os cadastros foram unidos. No momento, os dois ainda existem. Confira o resultado antes de repetir.",
      ),
    ).toBeInTheDocument();
    expect(await screen.findByText("Engenheira")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await confirm();
    await waitFor(() => expect(sent).toEqual([[bia.id, { version: 3, other_id: beatriz.id, other_version: 8 }]]));
  });

  it("points to the list when the answer is lost and nothing can be read", async () => {
    server.use(
      http.post("*/api/contacts/:id/merge", () => {
        server.use(http.get("*/api/contacts/:id", () => refuse(500)));
        return HttpResponse.error();
      }),
    );
    open(beatriz);
    await screen.findByText("Arquiteta");
    await confirm();
    const text = /^Não deu para confirmar se os cadastros foram unidos\. .*confira em Clientes antes de repetir\.$/i;
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it.each([
    ["the discarded one", [beatriz.id]],
    ["the one that stays", [bia.id]],
    ["both", [bia.id, beatriz.id]],
  ])("leaves, and the other tabs forget it, when the answer is lost and %s is gone", async (_, gone) => {
    const otherTab = new BroadcastChannel("customer-erasure");
    onTestFinished(() => otherTab.close());
    const heard: string[] = [];
    otherTab.onmessage = ({ data }) => heard.push(data.id);
    server.use(
      http.post("*/api/contacts/:id/merge", () => {
        people = Object.fromEntries(Object.entries(people).filter(([id]) => !gone.includes(id)));
        return HttpResponse.error();
      }),
    );
    open(beatriz);
    await screen.findByText("Arquiteta");
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith("/clientes", {
        warning: "Não encontramos este cliente. Ele pode ter sido removido ou unido a outro cadastro.",
      }),
    );
    await waitFor(() => expect(heard.sort()).toEqual([...gone].sort()));
  });

  it("asks the API, with the versions shown, whether the documents are the same", async () => {
    const asked = vi.fn();
    const rg = { ending: "67" };
    people = { [bia.id]: { ...bia, rg }, [beatriz.id]: { ...beatriz, rg } };
    server.use(
      http.post("*/api/contacts/:id/merge-comparison", async ({ request, params }) => {
        asked(params.id, await request.json());
        return HttpResponse.json({ data: { different: ["rg"] } });
      }),
    );
    open(beatriz);
    expect(await screen.findByText("Será descartado: RG diferente, com o mesmo final")).toBeInTheDocument();
    expect(asked).toHaveBeenCalledWith(bia.id, { version: 3, other_id: beatriz.id, other_version: 7 });
  });

  it("does not ask for who cannot read documents, and still merges", async () => {
    const asked = vi.fn();
    const rg = { ending: "67" };
    people = { [bia.id]: { ...bia, rg }, [beatriz.id]: { ...beatriz, rg } };
    server.use(http.post("*/api/contacts/:id/merge-comparison", () => void asked()));
    renderSignedIn(<Actions start={beatriz} />, ["customer:read", "customer:write", "customer:manage"]);
    expect(await screen.findByText(/^Só comparamos o final\. .* o do outro cadastro será descartado\.$/)).toBeInTheDocument();
    await confirm();
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(asked).not.toHaveBeenCalled();
  });

  it("shows no result when the documents could not be compared", async () => {
    server.use(http.post("*/api/contacts/:id/merge-comparison", () => refuse(500)));
    open(beatriz);
    expect(await screen.findByText("Não foi possível comparar os cadastros.")).toBeInTheDocument();
    expect(screen.queryByText("Fica como está")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Unir cadastros" })).not.toBeInTheDocument();
  });

  it("names the deal where one buys and the other sells", async () => {
    server.use(http.post("*/api/contacts/:id/merge", () => refuse(422, { code: "opposite_sides", deal })));
    open(beatriz);
    await screen.findByRole("region", { name: "Resultado" });
    await confirm();
    expect(await screen.findByText(/um comprando e outro vendendo/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Apartamento Exemplo/ })).toHaveAttribute("href", `/negocios/${deal.id}`);
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("explains two different documents, and changes nothing", async () => {
    const message = "Os documentos são diferentes, então parecem ser pessoas diferentes.";
    server.use(http.post("*/api/contacts/:id/merge", () => refuse(422, { field: "document", message })));
    open(beatriz);
    await screen.findByRole("region", { name: "Resultado" });
    await confirm();
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("does not offer an anonymized record", async () => {
    people[beatriz.id] = { ...beatriz, name: "Pessoa removida", anonymized_on: "2026-12-22" };
    open(beatriz);
    expect(await screen.findByRole("heading", { name: "Não encontramos um dos cadastros" })).toBeInTheDocument();
  });

  it("leaves the focus where it is when the comparison arrives", async () => {
    const { held, release } = hold();
    server.use(
      http.get("*/api/deals", async () => {
        await held;
        return page([]);
      }),
    );
    open(beatriz);
    const back = await screen.findByRole("button", { name: "Voltar" });
    back.focus();
    release();
    await screen.findByRole("region", { name: "Resultado" });
    expect(back).toHaveFocus();
  });

  it("says that the properties come together, only where there are properties", async () => {
    const { unmount } = open(beatriz);
    expect(await screen.findByText(/^Negócios, linha do tempo, .* ficam juntos\.$/)).toBeInTheDocument();
    unmount();
    open(beatriz, "individual", true);
    expect(await screen.findByText(/^Negócios, imóveis, linha do tempo, .* ficam juntos\.$/)).toBeInTheDocument();
  });

  it("says when one of them is gone", async () => {
    delete people[beatriz.id];
    open(beatriz);
    expect(await screen.findByRole("heading", { name: "Não encontramos um dos cadastros" })).toBeInTheDocument();
  });
});

describe("exporting", () => {
  let blobs: Blob[];
  const click = vi.fn();

  beforeEach(() => {
    blobs = [];
    click.mockReset();
    vi.stubGlobal(
      "URL",
      Object.assign(URL, {
        createObjectURL: vi.fn((blob: Blob) => {
          blobs.push(blob);
          return "blob:exemplo";
        }),
        revokeObjectURL: vi.fn(),
      }),
    );
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
      click(this.download, this.getAttribute("href"));
    });
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("says that the properties go along, only where there are properties", async () => {
    const { unmount } = open();
    await press("Exportar dados");
    expect(await screen.findByText(/^O arquivo reúne os dados desta pessoa/)).toBeInTheDocument();
    expect(screen.getByText(/os arquivos dele que não estão no nome desta não entram, nem como lista\.$/)).toBeInTheDocument();
    expect(screen.queryByText(/imóveis|locações/)).not.toBeInTheDocument();
    unmount();
    open(undefined, "individual", true);
    await press("Exportar dados");
    expect(
      await screen.findByText(
        "O contrato e as vistorias das locações entram só como lista, com o tipo e a data. Se a pessoa pedir o arquivo, abra e cubra os dados das outras pessoas antes de entregar.",
      ),
    ).toBeInTheDocument();
    expect(await screen.findByText(/^Vão também os imóveis .*, inclusive os removidos, com endereço, matrícula.* As fotos e os arquivos dos imóveis entram só como lista.*cubra os dados de outras pessoas antes de entregar\. Os de um imóvel removido só abrem depois de restaurar o imóvel\..*revise antes de entregar\.$/)).toBeInTheDocument();
  });

  it("says after the download that the files of a rental are only listed, with the area off", async () => {
    const rentals = [{ property_code: "IM-0001", has_ending_reason: false, has_adjustment_index: false, is_removed: false }];
    server.use(http.post("*/api/contacts/:id/exports", () => HttpResponse.json({ data: { activities: [], files_of_removed_deals: 0, rentals } })));
    open();
    await press("Exportar dados");
    await press("Baixar arquivo");
    // Nothing of opening them: without the area nobody can.
    const notice = await screen.findByText("O contrato e as vistorias das locações entram só como lista, com o tipo e a data.");
    expect(notice.closest("[tabindex='-1']")).toHaveFocus();
  });

  it("downloads a file without the name, revokes it and keeps nothing in the cache", async () => {
    const timer = vi.spyOn(globalThis, "setTimeout");
    server.use(http.post("*/api/contacts/:id/exports", () => HttpResponse.json({ data: { contact: "529.982.247-25", activities: [] } })));
    const { client } = open();
    await press("Exportar dados");
    await press("Baixar arquivo");
    await waitFor(() => expect(click).toHaveBeenCalledWith("dados-do-cliente.json", "blob:exemplo"));
    expect(blobs).toHaveLength(1);
    expect(blobs[0]?.type).toBe("application/json");
    const revoke = timer.mock.calls.find(([, delay]) => delay === 40_000)?.[0];
    if (typeof revoke === "function") revoke();
    expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:exemplo");
    const cached = [client.getQueryCache().getAll(), client.getMutationCache().getAll()].flat().map(({ state }) => state);
    expect(JSON.stringify(cached)).not.toContain("529.982");
    expect(JSON.stringify([{ ...localStorage }, { ...sessionStorage }, window.location.href])).not.toContain("529.982");
  });

  it.each([
    [1, "1 arquivo de negócio removido não pode ser aberto aqui. Fale com o suporte."],
    [3, "3 arquivos de negócios removidos não podem ser abertos aqui. Fale com o suporte."],
  ])("says that %i files of removed deals cannot be opened", async (files_of_removed_deals, text) => {
    server.use(http.post("*/api/contacts/:id/exports", () => HttpResponse.json({ data: { activities: [], files_of_removed_deals } })));
    open();
    await press("Exportar dados");
    await press("Baixar arquivo");
    const notice = await screen.findByText(text);
    expect(notice.closest("[tabindex]")).toHaveFocus();
  });

  it("says after the download that the person was referred, and not to give the name for now", async () => {
    const referral = { recorded_at: "2026-12-10T13:30:00Z", note: null, invalid_reason: null };
    server.use(http.post("*/api/contacts/:id/exports", () => HttpResponse.json({ data: { activities: [], files_of_removed_deals: 0, referral } })));
    open();
    await press("Exportar dados");
    expect(screen.queryByText(/chegou por indicação/)).not.toBeInTheDocument();
    await press("Baixar arquivo");
    const notice = await screen.findByText(
      "Esta pessoa chegou por indicação. O arquivo diz que a conta sabe quem indicou, mas não traz o nome. Se ela perguntar quem foi, não informe o nome por enquanto: ele é dado de outra pessoa.",
    );
    expect(notice.closest("[tabindex='-1']")).toHaveFocus();
  });

  const note = "Prima da Rosa Exemplo.";
  const history = (kind: string, text: string | null) => ({ kind, text, occurred_at: "2026-12-11T13:30:00Z", is_removed: false });
  const wrongName = history("referral_changed", "Disse Rosa,\nera Bento.");
  it.each([
    [
      "the note and the reason",
      { note, invalid_reason: null },
      [wrongName],
      "leva a observação e o motivo da troca como foram escritos. Leia os dois antes de entregar: eles podem trazer o nome dessa pessoa.",
      ["Observação", "Motivo da troca"],
      [note, "Disse Rosa,\nera Bento."],
    ],
    [
      "only the note",
      { note, invalid_reason: null },
      [history("referral_changed", null), history("note", "Outra conversa.")],
      "leva a observação como foi escrita. Leia antes de entregar: ela pode trazer o nome dessa pessoa.",
      ["Observação"],
      [note],
    ],
    [
      "only the reason, of a referral that was removed",
      undefined,
      [history("referral_removed", "Engano.")],
      "leva o motivo da remoção como foi escrito. Leia antes de entregar: ele pode trazer o nome dessa pessoa.",
      ["Motivo da remoção"],
      ["Engano."],
    ],
    [
      "every one of many",
      { note, invalid_reason: "Já era cliente." },
      [wrongName, history("referral_changed", "Era Caio.")],
      "leva a observação, o motivo de não valer e os motivos das trocas como foram escritos. Leia todos antes de entregar: eles podem trazer o nome dessa pessoa.",
      ["Observação", "Por que não vale", "Motivo da troca", "Motivo da troca"],
      [note, "Já era cliente.", "Disse Rosa,\nera Bento.", "Era Caio."],
    ],
  ])("shows what the file says about who referred: %s", async (_, typed, activities, text, labels, texts) => {
    const referral = typed && { recorded_at: "2026-12-10T13:30:00Z", ...typed };
    const data = { files_of_removed_deals: 0, referral, activities };
    server.use(http.post("*/api/contacts/:id/exports", () => HttpResponse.json({ data })));
    open();
    await press("Exportar dados");
    await press("Baixar arquivo");
    const warning = await screen.findByText(`O arquivo não diz quem indicou, mas ${text}`);
    const notice = warning.closest<HTMLElement>("[role=note]")!;
    expect(within(notice).getAllByRole("term").map((term) => term.textContent)).toEqual(labels);
    expect(within(notice).getAllByRole("definition").map((definition) => definition.textContent)).toEqual(texts);
    expect(warning.closest("[tabindex='-1']")).toHaveFocus();
  });

  it("shows what was typed about who referred a property of the person, and says after it that there was a referral", async () => {
    const property_referrals = [
      { property_code: "IM-0002", recorded_at: "2026-12-10T13:30:00Z", note, invalid_reason: null, change_reasons: ["Era Bento."] },
      { property_code: "IM-0003", recorded_at: null, note: null, invalid_reason: null, change_reasons: ["Engano."] },
    ];
    const data = { files_of_removed_deals: 0, activities: [], property_referrals };
    server.use(http.post("*/api/contacts/:id/exports", () => HttpResponse.json({ data })));
    open();
    await press("Exportar dados");
    await press("Baixar arquivo");
    const warning = await screen.findByText(
      "O arquivo não diz quem indicou, mas leva a observação e os motivos das trocas e das remoções nos imóveis como foram escritos. Leia todos antes de entregar: eles podem trazer o nome dessa pessoa.",
    );
    const notice = within(warning.closest<HTMLElement>("[role=note]")!);
    expect(notice.getAllByRole("definition").map(({ textContent }) => textContent)).toEqual([note, "Era Bento.", "Engano."]);
    expect(screen.queryByText(/chegou por indicação/)).not.toBeInTheDocument();
    await press("Baixar mesmo assim");
    expect(await screen.findByText(/^Um imóvel desta pessoa chegou por indicação\./)).toBeInTheDocument();
    expect(screen.queryByText(/^Esta pessoa chegou por indicação/)).not.toBeInTheDocument();
  });

  describe("with something to read first", () => {
    const data = { files_of_removed_deals: 1, referral: { recorded_at: "2026-12-10T13:30:00Z", note, invalid_reason: null }, activities: [] };
    let asked: number;
    beforeEach(() => {
      asked = 0;
      server.use(
        http.post("*/api/contacts/:id/exports", () => {
          asked += 1;
          return HttpResponse.json({ data });
        }),
      );
    });
    const prepare = async () => {
      await press("Exportar dados");
      expect(screen.queryByText(note)).not.toBeInTheDocument();
      await press("Baixar arquivo");
      await screen.findByText(note);
    };

    it("saves the file only on the second press, without asking for it again", async () => {
      open();
      await prepare();
      expect(screen.queryByRole("button", { name: "Baixar arquivo" })).not.toBeInTheDocument();
      expect(blobs).toEqual([]);
      expect(screen.queryByText("Arquivo baixado.")).not.toBeInTheDocument();
      await press("Baixar mesmo assim");
      expect(JSON.parse(await blobs[0].text())).toEqual(data);
      expect([blobs.length, click.mock.calls.length, asked]).toEqual([1, 1, 1]);
      const after = await screen.findByText(/^1 arquivo de negócio removido/);
      expect(after.closest("[tabindex='-1']")).toHaveFocus();
      expect(screen.getByText(note)).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Baixar arquivo" })).toBeEnabled();
    });

    it("delivers nothing when it is closed, and starts over the next time", async () => {
      open();
      await prepare();
      await press("Cancelar");
      await waitFor(() => expect(screen.getByRole("button", { name: "Exportar dados" })).toHaveFocus());
      expect(screen.queryByText(note)).not.toBeInTheDocument();
      expect([blobs.length, click.mock.calls.length]).toEqual([0, 0]);
      await prepare();
      expect([blobs.length, asked]).toEqual([0, 2]);
    });

    it("lets go of the file when the page is left with the sheet open", async () => {
      const place = (mode: "visible" | "hidden") => (
        <Activity mode={mode}>
          <Actions />
        </Activity>
      );
      const { rerender } = renderSignedIn(place("visible"), owner);
      await prepare();
      rerender(place("hidden"));
      rerender(place("visible"));
      expect(await screen.findByRole("button", { name: "Baixar arquivo" })).toBeEnabled();
      expect(screen.queryByText(note)).not.toBeInTheDocument();
      expect(blobs).toEqual([]);
    });
  });

  it("has nothing to read when nothing was typed about who referred", async () => {
    const referral = { recorded_at: "2026-12-10T13:30:00Z", note: null, invalid_reason: null };
    const data = { files_of_removed_deals: 0, referral, activities: [history("referral_changed", null), history("note", "Outra conversa.")] };
    server.use(http.post("*/api/contacts/:id/exports", () => HttpResponse.json({ data })));
    open();
    await press("Exportar dados");
    await press("Baixar arquivo");
    expect(await screen.findByText(/^Esta pessoa chegou por indicação/)).toBeInTheDocument();
    expect(screen.queryByText(/^O arquivo não diz quem indicou/)).not.toBeInTheDocument();
  });

  it("says in which rentals a text was left out of the file, and nothing when there is none", async () => {
    const rental = (property_code: string, has_ending_reason: boolean, has_adjustment_index: boolean, is_removed = false) => ({
      property_code,
      has_ending_reason,
      has_adjustment_index,
      is_removed,
    });
    let rentals = [
      rental("IM-0042", true, false),
      rental("IM-0042", false, true),
      rental("IM-0050", false, true),
      rental("IM-0061", false, false),
    ];
    server.use(
      http.post("*/api/contacts/:id/exports", () => HttpResponse.json({ data: { activities: [], files_of_removed_deals: 1, rentals } })),
    );
    open();
    await press("Exportar dados");
    await press("Baixar arquivo");
    const notice = await screen.findByText(/Confira em IM-0042 e IM-0050 e entregue à parte o que for desta pessoa\.$/);
    expect(notice.closest("[tabindex]")).toHaveFocus();
    expect(notice.closest("[tabindex]")).toHaveTextContent("1 arquivo de negócio removido");
    rentals = [rental("IM-0042", true, false), rental("IM-0050", false, true, true), rental("IM-0061", false, false, true)];
    await press("Baixar arquivo");
    expect(
      await screen.findByText(/desta pessoa\. O imóvel IM-0050 foi removido: restaure antes de conferir\.$/),
    ).toBeInTheDocument();
    rentals = [rental("IM-0042", true, true, true), rental("IM-0050", false, true, true)];
    await press("Baixar arquivo");
    expect(await screen.findByText(/Os imóveis IM-0042 e IM-0050 foram removidos: restaure antes de conferir\.$/)).toBeInTheDocument();
    rentals = [rental("IM-0061", false, false)];
    await press("Baixar arquivo");
    await waitFor(() => expect(click).toHaveBeenCalledTimes(4));
    expect(screen.queryByText(/entregue à parte/)).not.toBeInTheDocument();
  });

  it("has its own text for the limit of the hour", async () => {
    server.use(
      http.post("*/api/contacts/:id/exports", () => refuse(429, { code: "rate_limited" }, { "Retry-After": "600" })),
    );
    open();
    await press("Exportar dados");
    await press("Baixar arquivo");
    expect(
      await screen.findByText("Você chegou ao limite de 10 exportações por hora. Tente de novo em 10 minutos."),
    ).toBeInTheDocument();
    expect(click).not.toHaveBeenCalled();
  });

  it.each([
    ["600", "Tente de novo em 10 minutos."],
    ["3600", "Tente de novo em 1 hora."],
    ["14500", "Tente de novo em 5 horas."],
    [undefined, "Tente de novo mais tarde."],
  ])("in an agency, has one text for the two limits (%s s)", async (seconds, wait) => {
    server.use(
      http.post("*/api/contacts/:id/exports", () =>
        refuse(429, { code: "rate_limited" }, seconds ? { "Retry-After": seconds } : {}),
      ),
    );
    open(undefined, "agency");
    await press("Exportar dados");
    await press("Baixar arquivo");
    expect(
      await screen.findByText(`Você chegou ao limite de exportações, de 10 por hora e 50 por dia. ${wait}`),
    ).toBeInTheDocument();
  });

  it("downloads nothing after the sheet is closed", async () => {
    const { held, release } = hold();
    const answered = vi.fn();
    server.use(
      http.post("*/api/contacts/:id/exports", async () => {
        await held;
        answered();
        return HttpResponse.json({ data: {} });
      }),
    );
    open();
    await press("Exportar dados");
    await press("Baixar arquivo");
    await screen.findByRole("button", { name: "Preparando…" });
    await press("Cancelar");
    release();
    await waitFor(() => expect(answered).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByRole("button", { name: "Exportar dados" })).toHaveFocus());
    expect(click).not.toHaveBeenCalled();
  });
});

describe("anonymizing", () => {
  const type = async (name = "bia inventada") =>
    userEvent.type(await screen.findByLabelText("Digite Bia Inventada para confirmar"), name);
  const submit = () => userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Anonimizar" }));

  it("shows the deals of the preview before the field, and leaves with a new page", async () => {
    preview = [
      { ...deal, is_removed: false, has_left: false },
      { id: "removido", property_title: "Casa Exemplo", is_removed: true, has_left: false },
    ];
    open();
    await press("Anonimizar");
    const live = await screen.findByRole("list", { name: "Nestes negócios há outra pessoa. Textos, arquivos e follow-ups dela ficam; confira se citam quem pediu." });
    expect(within(live).getByRole("link", { name: /Apartamento Exemplo/ })).toHaveAttribute("target", "_blank");
    const removed = screen.getByRole("list", { name: /Estes negócios removidos serão apagados/ });
    expect(removed).toHaveTextContent("Casa Exemplo");
    expect(within(removed).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.getByText(/já saiu não aparecem aqui/)).toBeInTheDocument();
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(
      /Apaga de vez.*Confira também se a pessoa está em Clientes ou em Removidos com outro cadastro\./,
    );
    await type();
    await submit();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/clientes", "Dados apagados."));
    expect(sent).toEqual([{ name: "bia inventada", erased_property_ids: [], erased_rental_file_ids: [], leaving_unit_ids: [], leaving_reservation_ids: [], erased_authorization_ids: [] }]);
  });

  it("names without a link the deal that left the agency with its broker", async () => {
    preview = [{ ...deal, is_removed: false, has_left: true }];
    open();
    await press("Anonimizar");
    const live = await screen.findByRole("list", { name: "Nestes negócios há outra pessoa. Textos, arquivos e follow-ups dela ficam e podem citar quem pediu." });
    expect(live).toHaveTextContent("Apartamento Exemplo (saiu da imobiliária)");
    expect(within(live).queryByRole("link")).not.toBeInTheDocument();
  });

  it("names without a link each property that left the agency, and asks nothing about it that cannot be done", async () => {
    const left = { property_id: "saiu", code: "IM-0007", is_removed: false, has_left: true };
    owned = [{ id: "saiu", code: "IM-0007", title: "Casa Exemplo", is_removed: false, has_left: true, has_other_owners: true }];
    rentalFiles = [{ id: "f1", property_id: "saiu", code: "IM-0007", is_property_removed: false, has_left: true, kind: "contract", sent_at: "2020-05-10T15:00:00Z" }];
    rentalMoney = [{ property_id: "saiu", code: "IM-0007", is_property_removed: false, has_left: true, is_party: true, has_money_to_transfer: true, has_excess_to_return: false }];
    keptOfProperties = {
      ...keptOfProperties,
      kept_property_files: [{ ...left, id: "a", kind: "registry_record", file_name: "matricula.pdf" }],
      kept_property_photos: [{ ...left, count: 2 }],
      erased_property_authorizations: [{ ...left, ids: [], count: 1, signed_files: 0 }],
    };
    open(undefined, undefined, true);
    await press("Anonimizar");
    expect(await screen.findByRole("list", { name: /outro proprietário.*Eles podem citar esta pessoa:$/ })).toHaveTextContent("IM-0007, Casa Exemplo (saiu da imobiliária)");
    expect(screen.getByRole("list", { name: /só esta pessoa deu é apagada/ })).toHaveTextContent("IM-0007 (saiu da imobiliária): 1 autorização");
    expect(screen.getByRole("list", { name: "Dinheiro de locações" })).toHaveTextContent("IM-0007 (saiu da imobiliária)");
    expect(screen.getByRole("list", { name: "Arquivos e fotos que ficam" })).toHaveTextContent("IM-0007 (saiu da imobiliária)Matrícula: matricula.pdf2 fotos");
    expect(screen.getByRole("list", { name: /não apague ainda/ })).toHaveTextContent("IM-0007 (saiu da imobiliária): Contrato");
    expect(screen.queryByRole("link", { name: /IM-0007/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/Guarde uma cópia|troque antes|Confira se citam/)).not.toBeInTheDocument();
  });

  it("still opens the property that stays, beside one that left the agency", async () => {
    const left = { property_id: "saiu", code: "IM-0007", is_removed: false, has_left: true, count: 2 };
    keptOfProperties.kept_property_photos = [left, { ...left, property_id: "fica", code: "IM-0008", has_left: false }];
    open(undefined, undefined, true);
    await press("Anonimizar");
    expect(await screen.findByRole("link", { name: /IM-0008/ })).toHaveAttribute("href", "/imoveis/fica");
    expect(screen.getByText("O que é de um imóvel que saiu da imobiliária não pode mais ser aberto nem trocado aqui.")).toBeInTheDocument();
  });

  it("says what is erased of the properties that nobody else owns, and what stays", async () => {
    owned = [
      { id: "so-dela", code: "IM-0001", title: "Casa Exemplo", is_removed: false, has_left: false, has_other_owners: false },
      { id: "dos-dois", code: "IM-0002", title: "Lote Exemplo", is_removed: false, has_left: false, has_other_owners: true },
      { id: "removido", code: "IM-0003", title: "Sala Exemplo", is_removed: true, has_left: false, has_other_owners: true },
    ];
    open(undefined, undefined, true);
    await press("Anonimizar");
    expect(await screen.findByRole("heading", { level: 3, name: "Imóveis desta pessoa" })).toBeInTheDocument();
    const erased = screen.getByRole("list", { name: /^Nestes imóveis não há outro proprietário/ });
    expect(within(erased).getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual(["IM-0001, Casa Exemplo"]);
    expect(within(erased).queryByRole("link")).not.toBeInTheDocument();
    const kept = screen.getByRole("list", { name: /^Estes imóveis têm outro proprietário e continuam como estão, com as fotos e os arquivos\. Confira/ });
    expect(within(kept).getByRole("link")).toHaveAttribute("href", "/imoveis/dos-dois");
    expect(kept).toHaveTextContent("IM-0003, Sala Exemplo (removido)");
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(/Sai: endereço, bairro, matrícula.*, fotos, arquivos e a autorização para anunciar que só esta pessoa deu\./);
    expect(screen.queryByRole("heading", { name: /que ficam$/ })).not.toBeInTheDocument();
    const copiedTitle = "Os negócios ligados a estes imóveis guardam uma cópia do título. Confira se ela cita a pessoa.";
    for (const group of [erased, kept]) expect(group.parentElement).toHaveTextContent(copiedTitle);
  });

  it.each([
    [true, /, anotações, textos do anúncio, fotos, arquivos e a autorização/],
    [false, /, anotações, fotos, arquivos e a autorização/],
  ])("names the texts of the ad among what is erased when they are on: %s", async (ad_texts_enabled, said) => {
    owned = [{ id: "so-dela", code: "IM-0001", title: "Casa Exemplo", is_removed: false, has_left: false, has_other_owners: false }];
    const { client } = open(undefined, undefined, true);
    act(() => {
      client.setQueryData<components["schemas"]["CurrentUserDto"]>(currentUserKey, (user) => user && { ...user, ad_texts_enabled });
    });
    await press("Anonimizar");
    expect(await screen.findByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(said);
  });

  it("says the same with properties off, because what is erased does not come back when they are turned on", async () => {
    owned = [
      { id: "so-dela", code: "IM-0001", title: "Casa Exemplo", is_removed: false, has_left: false, has_other_owners: false },
      { id: "dos-dois", code: "IM-0002", title: "Lote Exemplo", is_removed: false, has_left: false, has_other_owners: true },
    ];
    open();
    await press("Anonimizar");
    expect(await screen.findByRole("list", { name: /^Nestes imóveis não há outro proprietário/ })).toHaveTextContent("IM-0001, Casa Exemplo");
    const kept = screen.getByRole("list", { name: /^Estes imóveis têm outro proprietário/ });
    expect(kept).toHaveTextContent("IM-0002, Lote Exemplo");
    // The page of the property is not there to open.
    expect(within(kept).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(
      /IM-0001, Casa Exemplo.*O imóvel vai para Fora do mercado e não pode mais ser editado\./,
    );
    await type();
    await submit();
    await waitFor(() => expect(sent).toEqual([expect.objectContaining({ erased_property_ids: ["so-dela"] })]));
  });

  it("lists the files of old rentals that are erased, and sends only the ones that it showed", async () => {
    const file = { id: "f1", property_id: "a", code: "IM-0001", is_property_removed: false, has_left: false, kind: "contract" as const, sent_at: "2020-05-10T15:00:00Z" };
    rentalFiles = [file, { ...file, id: "f2", property_id: "b", code: "IM-0002", is_property_removed: true, kind: "inspection" }];
    open(undefined, undefined, true);
    await press("Anonimizar");
    const list = await screen.findByRole("list", { name: /Guarde uma cópia antes, se precisar/ });
    const rows = within(list).getAllByRole("listitem");
    expect(rows[0]).toHaveTextContent(/^IM-0001 \(abre em nova aba\): Contrato, enviado em 10\/05\/2020/);
    expect(rows[1]).toHaveTextContent(/^IM-0002 \(removido\): Vistoria, enviado em 10\/05\/2020/);
    expect(within(list).getAllByRole("link")).toHaveLength(1);
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(/Estes arquivos são apagados/);
    server.use(
      http.post("*/api/contacts/:id/anonymize", async ({ request }) => {
        sent.push(await request.json());
        rentalFiles = [{ ...file, id: "f3" }];
        return refuse(409, { code: "conflict" });
      }),
    );
    await type();
    await submit();
    await waitFor(() => expect(screen.getByLabelText(/^Digite Bia/)).toHaveValue(""));
    expect(sent).toEqual([expect.objectContaining({ erased_rental_file_ids: ["f1", "f2"], leaving_unit_ids: [], leaving_reservation_ids: [] })]);
    await type();
    await submit();
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toMatchObject({ erased_rental_file_ids: ["f3"], leaving_unit_ids: [], leaving_reservation_ids: [] });
  });

  it("says which units leave the deals and how many reservations, and sends the ids that it showed", async () => {
    leavingUnits = [
      { id: "u1", block: "A", number: "101", development_name: "Residencial Inventado", reservation_ids: ["r1", "r2"] },
      { id: "u2", block: null, number: "7", development_name: "Loteamento Fictício", reservation_ids: [] },
    ];
    open();
    await press("Anonimizar");
    const list = await screen.findByRole("list", { name: "Unidades que saem do negócio (2)" });
    expect(within(list).getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
      "Bloco A · Unidade 101, Residencial Inventado",
      "Unidade 7, Loteamento Fictício",
    ]);
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(/Reservas que perdem o negócio: 2\./);
    await type();
    await submit();
    await waitFor(() =>
      expect(sent).toEqual([
        expect.objectContaining({ leaving_unit_ids: ["u1", "u2"], leaving_reservation_ids: ["r1", "r2"] }),
      ]),
    );
  });

  it("asks for a copy of the files of old rentals, and says which ones do not open any more", async () => {
    const file = { id: "f1", property_id: "fica", code: "IM-0001", is_property_removed: false, has_left: false, kind: "contract" as const, sent_at: "2020-05-10T15:00:00Z" };
    rentalFiles = [file, { ...file, id: "f2", property_id: "saiu", code: "IM-0002", has_left: true }];
    open(undefined, undefined, true);
    await press("Anonimizar");
    const list = await screen.findByRole("list", { name: /Guarde uma cópia antes, se precisar:$/ });
    expect(within(list).getAllByRole("link")).toHaveLength(1);
    expect(list).toHaveTextContent("IM-0002 (saiu da imobiliária): Contrato");
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(
      /O que é de um imóvel que saiu da imobiliária não pode mais ser aberto nem trocado aqui\./,
    );
  });

  it("asks for no copy of the files of old rentals when the area is not there to open them", async () => {
    rentalFiles = [
      { id: "f1", property_id: "a", code: "IM-0001", is_property_removed: false, has_left: false, kind: "contract", sent_at: "2020-05-10T15:00:00Z" },
    ];
    open();
    await press("Anonimizar");
    const list = await screen.findByRole("list", { name: /Você não consegue abri-los agora\. Se precisar de uma cópia, não apague ainda:$/ });
    expect(list).toHaveTextContent(/^IM-0001: Contrato, enviado em 10\/05\/2020/);
    expect(screen.queryByText(/Guarde uma cópia/)).not.toBeInTheDocument();
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(/não apague ainda/);
  });

  it("only says which rentals hold the person when the area is not there to end them", async () => {
    const held = { property_id: "a", code: "IM-0001", is_property_removed: false, has_left: false, has_end_passed: false, ends_on: null, ended_on: null, allowed_on: null };
    rentals = [held, { ...held, property_id: "b", code: "IM-0002", has_end_passed: true, ends_on: "2026-11-30" }];
    open();
    await press("Anonimizar");
    expect(await screen.findByText("Esta pessoa está na locação em vigor do imóvel IM-0001. Os dados dela só podem ser apagados depois que a locação acabar.")).toBeInTheDocument();
    expect(
      screen.getByText("O prazo da locação do imóvel IM-0002 terminou em 30/11/2026, e não há registro de que ela acabou. Os dados dela só podem ser apagados depois que a locação acabar."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Ver imóvel/ })).not.toBeInTheDocument();
  });

  it("says in which rentals there is still money, which refuses nothing", async () => {
    const rental = { property_id: "a", code: "IM-0001", is_property_removed: false, has_left: false, is_party: true, has_money_to_transfer: true, has_excess_to_return: true };
    rentalMoney = [
      rental,
      { ...rental, is_party: false, has_money_to_transfer: false },
      { ...rental, property_id: "b", code: "IM-0002", is_property_removed: true, has_excess_to_return: false },
    ];
    open(undefined, undefined, true);
    await press("Anonimizar");
    const list = await screen.findByRole("list", { name: "Dinheiro de locações" });
    const rows = within(list).getAllByRole("listitem");
    const toTransfer = "Ainda há dinheiro a repassar nesta locação. Depois de anonimizar, nada mais pode ser registrado nela.";
    const toReturn = "Ainda há dinheiro a devolver ao inquilino nesta locação. Depois de anonimizar, nada mais pode ser registrado nela.";
    expect(rows).toHaveLength(3);
    expect(rows[0]).toHaveTextContent(`Locação do imóvel IM-0001 (abre em nova aba):${toTransfer}${toReturn}`);
    expect(rows[1]).toHaveTextContent(`Locação anterior do imóvel IM-0001 (abre em nova aba):${toReturn}`);
    expect(rows[2]).toHaveTextContent(`Locação do imóvel IM-0002 (removido):${toTransfer}`);
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(/Ainda há dinheiro a repassar/);
    await type();
    await submit();
    await waitFor(() => expect(sent).toHaveLength(1));
  });

  it.each([null, []])("says nothing of money without the documents, or when there is none (%s)", async (none) => {
    rentalMoney = none;
    open();
    await press("Anonimizar");
    expect(await screen.findByLabelText(/^Digite Bia/)).toBeInTheDocument();
    expect(screen.queryByText(/dinheiro/i)).not.toBeInTheDocument();
  });

  it("lists the files that stay, also of a property about to close or that is no longer theirs", async () => {
    owned = [{ id: "so-dela", code: "IM-0001", title: "Casa Exemplo", is_removed: false, has_left: false, has_other_owners: false }];
    const file = { id: "a", property_id: "so-dela", code: "IM-0001", is_removed: false, has_left: false, kind: "authorization", file_name: "assinada.pdf" };
    keptOfProperties = {
      ...keptOfProperties,
      kept_property_files: [
        file,
        { ...file, id: "b", property_id: "vendido", code: "IM-0002", kind: "registry_record", file_name: "matricula.pdf" },
        { ...file, id: "c", property_id: "removido", code: "IM-0003", is_removed: true, kind: "floor_plan", file_name: "planta.pdf" },
      ],
      kept_property_photos: [
        { property_id: "vendido", code: "IM-0002", is_removed: false, has_left: false, count: 12 },
        { property_id: "removido", code: "IM-0003", is_removed: true, has_left: false, count: 1 },
      ],
    };
    open(undefined, undefined, true);
    await press("Anonimizar");
    const kept = await screen.findByRole("list", { name: "Arquivos e fotos que ficam" });
    expect([...kept.children].map(({ textContent }) => textContent)).toEqual([
      "IM-0001 (abre em nova aba)Autorização assinada: assinada.pdf",
      "IM-0002 (abre em nova aba)Matrícula: matricula.pdf12 fotos",
      "IM-0003 (removido)Planta: planta.pdf1 foto",
    ]);
    expect(within(kept).getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual([
      "/imoveis/so-dela",
      "/imoveis/vendido",
    ]);
    expect(screen.getByText(/que só esta pessoa deu, menos os arquivos da lista abaixo\./)).toBeInTheDocument();
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(
      /Se precisar, troque antes estes arquivos por uma cópia sem os dados desta pessoa\. O imóvel que ficar sem proprietário não pode mais ser editado.*só abrem depois de restaurar/,
    );
  });

  it("says where the authorizations go or stay, also when the person owns nothing any more", async () => {
    const row = { property_id: "vendido", code: "IM-0002", is_removed: false, has_left: false, count: 1, signed_files: 0 };
    keptOfProperties.erased_property_authorizations = [
      { ...row, ids: [] },
      { ...row, ids: [], property_id: "removido", code: "IM-0003", is_removed: true, signed_files: 1 },
      { ...row, ids: [], property_id: "varias", code: "IM-0004", count: 3, signed_files: 2 },
      { ...row, ids: [], property_id: "todas", code: "IM-0005", count: 2, signed_files: 2 },
    ];
    open(undefined, undefined, true);
    await press("Anonimizar");
    const erased = await screen.findByRole("list", { name: /^A autorização que só esta pessoa deu é apagada, também em imóvel que não é mais dela/ });
    expect(within(erased).getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
      "IM-0002 (abre em nova aba): 1 autorização",
      "IM-0003 (removido): 1 autorização, com o arquivo assinado",
      "IM-0004 (abre em nova aba): 3 autorizações, 2 com arquivo assinado",
      "IM-0005 (abre em nova aba): 2 autorizações, com os arquivos assinados",
    ]);
    expect(screen.queryByText(/outra pessoa também deu/)).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Imóveis desta pessoa" })).not.toBeInTheDocument();
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(/só esta pessoa deu é apagada.*IM-0002/);
  });

  it("says that an authorization goes with the only property of the person, and another stays without the name", async () => {
    owned = [{ id: "so-dela", code: "IM-0001", title: "Casa Exemplo", is_removed: false, has_left: false, has_other_owners: false }];
    const row = { property_id: "so-dela", code: "IM-0001", is_removed: false, has_left: false, count: 1, signed_files: 1 };
    keptOfProperties.erased_property_authorizations = [{ ...row, ids: [] }];
    keptOfProperties.kept_property_authorizations = [{ ...row, signed_files: 0 }];
    open();
    await press("Anonimizar");
    expect(await screen.findByRole("list", { name: /só esta pessoa deu é apagada/ })).toHaveTextContent("com o arquivo assinado");
    expect(screen.getByRole("list", { name: "A autorização que outra pessoa também deu continua, sem o nome desta:" })).toHaveTextContent("1 autorização");
  });

  it("says that a signed file that stays keeps the data of the person, and what another owner loses", async () => {
    owned = [{ id: "dos-dois", code: "IM-0002", title: "Lote Exemplo", is_removed: false, has_left: false, has_other_owners: true }];
    const row = { property_id: "dos-dois", code: "IM-0002", is_removed: false, has_left: false, count: 1, signed_files: 0 };
    keptOfProperties.erased_property_authorizations = [{ ...row, ids: [] }];
    keptOfProperties.kept_property_authorizations = [row, { ...row, property_id: "outro", code: "IM-0004", signed_files: 1 }];
    open();
    await press("Anonimizar");
    expect(
      await screen.findByRole("list", {
        name: "A autorização que outra pessoa também deu continua. O nome desta sai do cadastro, mas o arquivo assinado fica como está, com os dados dela:",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("list", {
        name: "Estes imóveis têm outro proprietário e continuam como estão, com as fotos e os arquivos, menos as autorizações apagadas da lista abaixo. Eles podem citar esta pessoa:",
      }),
    ).toBeInTheDocument();
  });

  it("only says why the files stay when the area is not there to replace them", async () => {
    keptOfProperties.kept_property_files = [
      { id: "a", property_id: "removido", code: "IM-0003", is_removed: true, has_left: false, kind: "floor_plan", file_name: "planta.pdf" },
    ];
    open();
    await press("Anonimizar");
    expect(await screen.findByRole("list", { name: "Arquivos que ficam" })).toHaveTextContent("planta.pdf");
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(
      /Os arquivos dos imóveis continuam guardados e podem ter dados desta pessoa\.[^]*Imóveis que já foram desta pessoa/,
    );
    expect(screen.queryByText(/troque antes|Confira antes|restaurar o imóvel/)).not.toBeInTheDocument();
  });

  it("counts the photos alone, without speaking of replacing files", async () => {
    keptOfProperties.kept_property_photos = [{ property_id: "vendido", code: "IM-0002", is_removed: false, has_left: false, count: 3 }];
    open();
    await press("Anonimizar");
    expect(await screen.findByRole("heading", { name: "Fotos que ficam" })).toBeInTheDocument();
    expect(screen.getByText("As fotos dos imóveis continuam guardadas e podem ter dados desta pessoa.")).toBeInTheDocument();
    expect(screen.queryByText(/troque antes/)).not.toBeInTheDocument();
  });

  it("only tells who has no property here that a former one is not listed", async () => {
    open(undefined, "individual", true);
    await press("Anonimizar");
    await screen.findByLabelText(/^Digite Bia/);
    expect(screen.getAllByText(/imóveis/i).map(({ textContent }) => textContent)).toEqual([
      "Imóveis que já foram desta pessoa e que ela não autorizou anunciar não aparecem aqui, e os textos e arquivos deles podem ainda citar o nome dela.",
    ]);
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveAccessibleDescription(/Imóveis que já foram desta pessoa/);
  });

  it("does not speak of properties while they are off", async () => {
    open();
    await press("Anonimizar");
    await screen.findByLabelText(/^Digite Bia/);
    expect(screen.queryByText(/imóveis/i)).not.toBeInTheDocument();
  });

  it("offers no confirmation while the preview has not come", async () => {
    server.use(http.get("*/api/contacts/:id/anonymize", () => refuse(422), { once: true }));
    open();
    await press("Anonimizar");
    await screen.findByText("Não foi possível carregar os negócios desta pessoa.");
    expect(screen.queryByLabelText(/^Digite/)).not.toBeInTheDocument();
    await press("Tentar novamente");
    expect(await screen.findByLabelText(/^Digite/)).toBeInTheDocument();
  });

  it("refuses another name on the field", async () => {
    server.use(
      http.post("*/api/contacts/:id/anonymize", () => refuse(422, { field: "name", message: "O nome não confere." })),
    );
    open();
    await press("Anonimizar");
    await type("Bianca");
    await submit();
    expect(await screen.findByText("O nome não confere.")).toBeInTheDocument();
    expect(screen.getByLabelText(/^Digite/)).toHaveFocus();
  });

  describe("a customer who came from an agency", () => {
    const label = "O cliente pediu para apagar também na imobiliária";
    const erased = { name: "bia inventada", erased_property_ids: [], erased_rental_file_ids: [], leaving_unit_ids: [], leaving_reservation_ids: [], erased_authorization_ids: [] };
    let answer: () => Response;
    beforeEach(() => {
      arrivedFrom = [{ departure_id: "saida", contact_id: "la" }];
      answer = () => new HttpResponse(null, { status: 204 });
      server.use(
        http.post("*/api/departures/:id/customers/:contact/requests", async ({ request, params }) => {
          sent.push([`${params.id}/${params.contact}`, await request.json()]);
          return answer();
        }),
      );
    });

    it("tells the agency only when it is ticked, and before anonymizing", async () => {
      const first = open();
      await press("Anonimizar");
      expect(await screen.findByRole("checkbox", { name: label })).not.toBeChecked();
      await type();
      await submit();
      await waitFor(() => expect(sent).toEqual([erased]));
      first.unmount();
      sent.length = 0;
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await submit();
      await waitFor(() => expect(sent).toEqual([["saida/la", { kind: "erasure" }], erased]));
    });

    it.each([
      [429, true],
      [0, true],
      [404, true],
      [429, false],
    ])("says after the person left that the agency was told, when it was (%s, %s)", async (status, ticked) => {
      const { held, release } = hold();
      server.use(
        http.post("*/api/contacts/:id/anonymize", async () => {
          await held;
          return status ? refuse(status) : HttpResponse.error();
        }),
      );
      const { rerender } = open();
      await press("Anonimizar");
      const box = await screen.findByRole("checkbox", { name: label });
      if (ticked) await userEvent.click(box);
      await type();
      await submit();
      await screen.findByText("Anonimizando…");
      if (ticked) await waitFor(() => expect(sent).toHaveLength(1));
      rerender(
        <>
          <ErasureWatch>Outra página</ErasureWatch>
          <Toaster />
        </>,
      );
      release();
      const told = /O pedido à imobiliária já foi enviado\.$/;
      if (status === 404) {
        await waitFor(() =>
          expect(replaceDocument).toHaveBeenCalledWith(expect.anything(), { warning: expect.stringMatching(told) }),
        );
        return;
      }
      const notice = await screen.findByText(/^“Anonimizar” /);
      if (ticked) expect(notice).toHaveTextContent(told);
      else expect(notice).not.toHaveTextContent(/imobiliária/);
    });

    it("says it also when the customer is gone with the page open", async () => {
      server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(404)));
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await submit();
      await waitFor(() =>
        expect(replaceDocument).toHaveBeenCalledWith("/clientes", {
          warning: expect.stringMatching(/^Não encontramos este cliente\. .* O pedido à imobiliária já foi enviado\.$/),
        }),
      );
    });

    it("says that one of two agencies was told", async () => {
      arrivedFrom.push({ departure_id: "outra", contact_id: "la" });
      let answers = 0;
      answer = () => (answers++ ? refuse(404) : new HttpResponse(null, { status: 204 }));
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await submit();
      expect(await screen.findByText(/desmarque a caixa\. Uma das imobiliárias já recebeu o pedido\.$/)).toBeInTheDocument();
      expect(replaceDocument).not.toHaveBeenCalled();
    });

    it("asks nothing of the agency for another name", async () => {
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type("Bianca");
      await submit();
      expect(await screen.findByText("O nome não confere.")).toBeInTheDocument();
      expect(screen.getByLabelText(/^Digite/)).toHaveFocus();
      expect(sent).toEqual([]);
      await userEvent.clear(screen.getByLabelText(/^Digite/));
      await type("  BÍA   inventada ");
      await submit();
      await waitFor(() => expect(sent).toHaveLength(2));
    });

    const notSent = "Não foi possível enviar o pedido à imobiliária, e nada foi anonimizado.";
    it.each([
      [404, `${notSent} Veja a página da sua saída. Para continuar, desmarque a caixa.`],
      [409, "A imobiliária já tem um pedido para apagar este cliente. Para continuar, desmarque a caixa."],
      [429, /^Não foi possível enviar .* Tente de novo ou desmarque a caixa\.$/],
      [500, /^Não deu para confirmar se o pedido chegou à imobiliária\. Nada foi anonimizado aqui\. Pode tentar de novo: o pedido não se repete\.$/],
      [0, /^Não deu para confirmar se o pedido chegou à imobiliária\./],
    ])("anonymizes nothing when the agency was not told (%s), and says why", async (status, text) => {
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      answer = () => (status ? refuse(status) : (HttpResponse.error() as Response));
      await submit();
      const alert = await screen.findByText(text);
      expect(alert.closest("[tabindex='-1']")).toHaveFocus();
      expect(sent).toHaveLength(1);
      expect(replaceDocument).not.toHaveBeenCalled();
      await userEvent.click(screen.getByRole("checkbox", { name: label }));
      await submit();
      await waitFor(() => expect(sent.at(-1)).toEqual(erased));
    });

    it("tells to try again when the server was busy", async () => {
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      answer = () => refuse(503, { code: "server_busy", message: "Muitos envios ao mesmo tempo." });
      await submit();
      expect(
        await screen.findByText(`${notSent} Muitos envios ao mesmo tempo. Tente de novo ou desmarque a caixa.`),
      ).toBeInTheDocument();
    });

    it.each([
      [429, /O pedido à imobiliária já foi enviado\. Os dados daqui ainda não foram apagados\./],
      [500, /^O pedido à imobiliária já foi enviado\.$/],
    ])("says that the agency was told when anonymizing fails after it (%s), and does not ask twice", async (status, text) => {
      server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(status), { once: true }));
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await submit();
      expect(await within(await screen.findByRole("alert")).findByText(text)).toBeInTheDocument();
      expect(screen.getAllByText(/O pedido à imobiliária já foi enviado/)).toHaveLength(1);
      expect(screen.queryByRole("checkbox", { name: label })).not.toBeInTheDocument();
      await submit();
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(sent).toEqual([["saida/la", { kind: "erasure" }], erased]);
    });

    it("says that the agency was told when what would be erased changed after it, and does not ask twice", async () => {
      const authorized = (id: string) => ({
        property_id: id, code: `IM-${id}`, is_removed: false, has_left: false, count: 1, signed_files: 0, ids: [id],
      });
      keptOfProperties.erased_property_authorizations = [authorized("0002")];
      server.use(
        http.post(
          "*/api/contacts/:id/anonymize",
          async ({ request }) => {
            sent.push(await request.json());
            return refuse(409, { code: "conflict" });
          },
          { once: true },
        ),
      );
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      keptOfProperties.erased_property_authorizations = [authorized("0004")];
      await submit();
      const alert = await screen.findByText(
        "O pedido à imobiliária já foi enviado. O que será apagado mudou, e nada foi apagado ainda. Confira a lista e digite o nome de novo.",
      );
      expect(document.activeElement).toContainElement(alert);
      expect(screen.getAllByText(/O pedido à imobiliária já foi enviado/)).toHaveLength(1);
      expect(screen.queryByRole("checkbox", { name: label })).not.toBeInTheDocument();
      expect(screen.getByLabelText(/^Digite/)).toHaveValue("");
      await type();
      await submit();
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(sent).toEqual([
        ["saida/la", { kind: "erasure" }],
        { ...erased, erased_authorization_ids: ["0002"] },
        { ...erased, erased_authorization_ids: ["0004"] },
      ]);
    });

    it("still says that the agency was told after the person leaves the page and comes back, and does not ask twice", async () => {
      server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(429), { once: true }));
      const place = (mode: "visible" | "hidden") => (
        <ErasureWatch>
          <Activity mode={mode}>
            <Actions />
          </Activity>
        </ErasureWatch>
      );
      const { rerender } = renderSignedIn(place("visible"), owner);
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await submit();
      await screen.findByText(/Os dados daqui ainda não foram apagados\./);
      rerender(place("hidden"));
      rerender(place("visible"));
      expect(await screen.findByLabelText(/^Digite/)).toHaveValue("");
      expect(screen.getByText("O pedido à imobiliária já foi enviado.")).toBeInTheDocument();
      expect(screen.queryByRole("checkbox", { name: label })).not.toBeInTheDocument();
      await type();
      await submit();
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(sent).toEqual([["saida/la", { kind: "erasure" }], erased]);
    });

    const reopen = async () => {
      await userEvent.keyboard("{Escape}");
      await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      await press("Anonimizar");
      expect(await screen.findByLabelText(/^Digite/)).toHaveValue("");
    };

    it("does not ask twice when the sheet is closed and opened again", async () => {
      server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(429), { once: true }));
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await submit();
      await screen.findByText(/Os dados daqui ainda não foram apagados\./);
      await reopen();
      expect(screen.getByText("O pedido à imobiliária já foi enviado.")).toBeInTheDocument();
      expect(screen.queryByRole("checkbox", { name: label })).not.toBeInTheDocument();
      await type();
      await submit();
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(sent).toEqual([["saida/la", { kind: "erasure" }], erased]);
    });

    // The API keeps one: telling_the_agency_again_leaves_one_request, in the backend.
    it("offers it again after a lost answer, without saying that it was sent", async () => {
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      answer = () => HttpResponse.error() as Response;
      await submit();
      await screen.findByText(/^Não deu para confirmar se o pedido chegou à imobiliária\./);
      await reopen();
      expect(screen.queryByText(/O pedido à imobiliária já foi enviado/)).not.toBeInTheDocument();
      expect(screen.getByRole("checkbox", { name: label })).not.toBeChecked();
      answer = () => new HttpResponse(null, { status: 204 });
      await userEvent.click(screen.getByRole("checkbox", { name: label }));
      await type();
      await submit();
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(sent).toEqual([["saida/la", { kind: "erasure" }], ["saida/la", { kind: "erasure" }], erased]);
    });

    it("asks once with two clicks", async () => {
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await userEvent.dblClick(within(screen.getByRole("dialog")).getByRole("button", { name: "Anonimizar" }));
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(sent).toEqual([["saida/la", { kind: "erasure" }], erased]);
    });

    it("does not say of another customer that the agency was told", async () => {
      server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(429)));
      const sheet = (contact: Person) => (
        <AnonymizeSheet contact={contact} sheet={{ open: true, onOpenChange: () => {}, onCloseAutoFocus: () => {} }} />
      );
      const { rerender } = renderSignedIn(sheet(bia), owner);
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await submit();
      await screen.findByText(/Os dados daqui ainda não foram apagados\./);
      rerender(sheet(beatriz));
      expect(await screen.findByRole("checkbox", { name: label })).toBeInTheDocument();
      expect(screen.queryByText(/O pedido à imobiliária já foi enviado/)).not.toBeInTheDocument();
    });

    it("closes without a question when the agency was told and nothing else was typed", async () => {
      server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(409, { code: "conflict" })));
      open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await submit();
      await screen.findByText(/^O pedido à imobiliária já foi enviado\. O que será apagado mudou/);
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });

    it("says it also to who left before the list changed", async () => {
      const { held, release } = hold();
      server.use(
        http.post("*/api/contacts/:id/anonymize", async () => {
          await held;
          return refuse(409, { code: "conflict" });
        }),
      );
      const { rerender } = open();
      await press("Anonimizar");
      await userEvent.click(await screen.findByRole("checkbox", { name: label }));
      await type();
      await submit();
      await waitFor(() => expect(sent).toHaveLength(1));
      rerender(
        <>
          <ErasureWatch>Outra página</ErasureWatch>
          <Toaster />
        </>,
      );
      release();
      expect(await screen.findByText(/^“Anonimizar” não foi feito\..* O pedido à imobiliária já foi enviado\.$/)).toBeInTheDocument();
    });

    it("keeps the tick of who did not ask the agency as it was when the list changed", async () => {
      server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(409, { code: "conflict" }), { once: true }));
      open();
      await press("Anonimizar");
      const box = await screen.findByRole("checkbox", { name: label });
      await type();
      await submit();
      expect(await screen.findByText(/^O que será apagado mudou/)).toBeInTheDocument();
      expect(box).not.toBeChecked();
      await userEvent.click(box);
      await type();
      await submit();
      await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
      expect(sent).toEqual([["saida/la", { kind: "erasure" }], erased]);
    });
  });

  const authorized = (property_id: string, ids: string[]) => ({
    property_id, code: `IM-${property_id}`, is_removed: false, has_left: false, count: ids.length, signed_files: 0, ids,
  });

  it("asks again when it would erase an authorization that was not on the screen", async () => {
    keptOfProperties.erased_property_authorizations = [authorized("0002", ["a", "b"]), authorized("0003", ["c"])];
    let after = () => refuse(409, { code: "conflict" });
    server.use(
      http.post("*/api/contacts/:id/anonymize", async ({ request }) => {
        sent.push(await request.json());
        return after();
      }),
    );
    const { client } = open();
    await press("Anonimizar");
    await type();
    // Read again behind the sheet: what is on the screen is still what was read first.
    keptOfProperties.erased_property_authorizations = [authorized("0004", ["d"])];
    await client.refetchQueries({ queryKey: ["customers", "anonymization-preview"] });
    expect(screen.queryByText(/IM-0004/)).not.toBeInTheDocument();
    await submit();
    const alert = await screen.findByText("O que será apagado mudou, e nada foi apagado ainda. Confira a lista e digite o nome de novo.");
    expect(document.activeElement).toContainElement(alert);
    expect(screen.getByRole("list", { name: /só esta pessoa deu é apagada/ })).toHaveTextContent(/^IM-0004/);
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveValue("");
    expect(sent).toEqual([{ name: "bia inventada", erased_property_ids: [], erased_rental_file_ids: [], leaving_unit_ids: [], leaving_reservation_ids: [], erased_authorization_ids: ["a", "b", "c"] }]);
    after = () => new HttpResponse(null, { status: 204 });
    await type();
    await submit();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
    expect(sent.at(-1)).toEqual({ name: "bia inventada", erased_property_ids: [], erased_rental_file_ids: [], leaving_unit_ids: [], leaving_reservation_ids: [], erased_authorization_ids: ["d"] });
  });

  it("sends the properties that lose their data, and shows the one that now does too", async () => {
    const property = (id: string, over = {}) => ({
      id, code: `IM-${id}`, title: "", is_removed: false, has_left: false, has_other_owners: false, ...over,
    });
    owned = [property("0001"), property("0002", { is_removed: true, has_left: false }), property("0003", { has_other_owners: true })];
    let after = () => refuse(409, { code: "conflict" });
    server.use(
      http.post("*/api/contacts/:id/anonymize", async ({ request }) => {
        sent.push(await request.json());
        return after();
      }),
    );
    open();
    await press("Anonimizar");
    await type();
    // The other owner left it after the sheet opened.
    owned = [property("0001"), property("0002", { is_removed: true, has_left: false }), property("0003")];
    await submit();
    expect(await screen.findByText(/^O que será apagado mudou/)).toBeInTheDocument();
    expect(sent).toEqual([{ name: "bia inventada", erased_property_ids: ["0001", "0002"], erased_rental_file_ids: [], leaving_unit_ids: [], leaving_reservation_ids: [], erased_authorization_ids: [] }]);
    expect(within(screen.getByRole("list", { name: /Quase tudo é apagado/ })).getAllByRole("listitem")).toHaveLength(3);
    expect(screen.queryByText(/têm outro proprietário/)).not.toBeInTheDocument();
    after = () => new HttpResponse(null, { status: 204 });
    await type();
    await submit();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
    expect(sent.at(-1)).toMatchObject({ erased_property_ids: ["0001", "0002", "0003"] });
  });

  it("does not show an old list as the new one when reading it again fails", async () => {
    server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(409, { code: "conflict" })));
    open();
    await press("Anonimizar");
    await type();
    server.use(http.get("*/api/contacts/:id/anonymize", () => refuse(500)));
    await submit();
    expect(await screen.findByText(/Não foi possível carregar a lista nova: digite o nome e tente de novo\.$/)).toBeInTheDocument();
    expect(screen.getByLabelText(/^Digite Bia/)).toHaveValue("");
  });

  it("says from which day it is allowed", async () => {
    server.use(
      http.post("*/api/contacts/:id/anonymize", () =>
        refuse(409, { code: "retention_period", closed_on: "2026-12-22", allowed_on: "2031-12-22" }),
      ),
    );
    open();
    await press("Anonimizar");
    await type();
    await submit();
    expect(await screen.findByRole("heading", { name: "Ainda não é possível anonimizar" })).toHaveFocus();
    expect(
      screen.getByText(
        "Este cliente participou de um negócio fechado em 22/12/2026. Precisamos guardar estes dados até 22/12/2031.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText(/^Digite/)).not.toBeInTheDocument();
    await press("Entendi");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("says that who owned the property of a closed deal is kept too", async () => {
    server.use(
      http.post("*/api/contacts/:id/anonymize", () =>
        refuse(409, { code: "retention_period", closed_on: "2026-12-22", allowed_on: "2031-12-22", as_owner: true }),
      ),
    );
    open();
    await press("Anonimizar");
    await type();
    await submit();
    expect(
      await screen.findByText(
        "Esta pessoa era proprietária do imóvel de um negócio fechado em 22/12/2026. Precisamos guardar estes dados até 22/12/2031.",
      ),
    ).toBeInTheDocument();
  });

  it("says that a rental that ended keeps the data", async () => {
    server.use(
      http.post("*/api/contacts/:id/anonymize", () =>
        refuse(409, { code: "retention_period", closed_on: "2026-11-30", allowed_on: "2031-11-30", of_rental: true }),
      ),
    );
    open();
    await press("Anonimizar");
    await type();
    await submit();
    expect(
      await screen.findByText(
        "Esta pessoa estava em uma locação encerrada em 30/11/2026. Os dados que provam o contrato ficam guardados até 30/11/2031.",
      ),
    ).toBeInTheDocument();
  });

  it("says which rentals hold the person before asking for the name, with no link to a removed property", async () => {
    const held = { property_id: "a", code: "IM-0001", is_property_removed: false, has_left: false, has_end_passed: false, ends_on: null, ended_on: null, allowed_on: null };
    rentals = [
      held,
      { ...held, property_id: "b", code: "IM-0002", is_property_removed: true, has_end_passed: true, ends_on: "2026-11-30" },
      { ...held, property_id: "c", code: "IM-0003", ended_on: "2026-10-31", allowed_on: "2031-10-31" },
    ];
    open(undefined, undefined, true);
    await press("Anonimizar");
    expect(await screen.findByRole("heading", { name: "Ainda não é possível anonimizar" })).toHaveFocus();
    expect(screen.getByText("Esta pessoa está na locação em vigor do imóvel IM-0001. Encerre a locação antes.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "O prazo da locação do imóvel IM-0002 terminou em 30/11/2026. Diga antes se ela foi renovada, segue sem prazo ou acabou.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Esta pessoa estava na locação do imóvel IM-0003, encerrada em 31/10/2026. Os dados que provam o contrato ficam guardados até 31/10/2031.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("E-mail, endereço, anotações e etiquetas já podem ser apagados na ficha.")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: /^Ver imóvel/ }).map((link) => link.getAttribute("href"))).toEqual(["/imoveis/a"]);
    expect(screen.queryByLabelText(/^Digite/)).not.toBeInTheDocument();
  });

  it("does not ask to end a rental of a property that left the agency", async () => {
    rentals = [{ property_id: "a", code: "IM-0001", is_property_removed: false, has_left: true, has_end_passed: false, ends_on: null, ended_on: null, allowed_on: null }];
    open(undefined, undefined, true);
    await press("Anonimizar");
    expect(
      await screen.findByText("Esta pessoa está na locação em vigor do imóvel IM-0001 (saiu da imobiliária). Os dados dela só podem ser apagados depois que a locação acabar."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Ver imóvel/ })).not.toBeInTheDocument();
  });

  it.each([
    [
      { waits_for_rental: true },
      "Esta pessoa está na locação em vigor de um imóvel que ainda não chegou a esta conta. Os dados dela só podem ser apagados depois que a locação acabar.",
    ],
    [
      { kept_until: "2031-10-31" },
      "Esta pessoa estava numa locação encerrada de um imóvel que ainda não chegou a esta conta. Os dados dela só podem ser apagados a partir de 31/10/2031.",
    ],
  ])("says before asking for the name that a property on the way holds the person: %o", async (held, text) => {
    onTheWay = { ...onTheWay, ...held };
    open();
    await press("Anonimizar");
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByLabelText(/^Digite/)).not.toBeInTheDocument();
  });

  it("says that what is still on the way is erased too, also to a screen reader", async () => {
    onTheWay = { ...onTheWay, erases_waiting_files: true };
    open();
    await press("Anonimizar");
    expect(await screen.findByLabelText(/^Digite/)).toHaveAccessibleDescription(
      /As fotos e os arquivos dos imóveis desta pessoa que ainda estão chegando da imobiliária também são apagados\./,
    );
  });

  it("goes to the export and back to its button", async () => {
    open();
    await press("Anonimizar");
    await screen.findByLabelText(/^Digite/);
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Exportar dados" }));
    expect(await screen.findByRole("dialog", { name: "Exportar dados de Bia Inventada" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByRole("dialog")).toHaveLength(1));
    await press("Cancelar");
    await waitFor(() => expect(screen.getByRole("button", { name: "Exportar dados" })).toHaveFocus());
  });

  it("does not close while it is being erased, nor pull back who already left", async () => {
    const { held, release } = hold();
    server.use(
      http.post("*/api/contacts/:id/anonymize", async () => {
        await held;
        return new HttpResponse(null, { status: 204 });
      }),
    );
    const { client, rerender } = open();
    client.setQueryData(["customers", "timeline", "contact", bia.id], "texto antigo");
    await press("Anonimizar");
    await type();
    await submit();
    await screen.findByRole("button", { name: "Anonimizando…" });
    await press("Cancelar");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    rerender(
      <>
        <ErasureWatch>Outra página</ErasureWatch>
        <Toaster />
      </>,
    );
    release();
    // The page where the person is now opens again: the record is still hidden in the document.
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", "Dados apagados."));
  });
});

it.each([403, 429])("keeps the name typed when anonymizing is refused with %s", async (status) => {
  server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(status)));
  open();
  await press("Anonimizar");
  const field = await screen.findByLabelText(/^Digite/);
  await userEvent.type(field, "Bia Inventada");
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Anonimizar" }));
  expect(await within(screen.getByRole("dialog")).findByRole("alert")).toBeInTheDocument();
  expect(field).toHaveValue("Bia Inventada");
  expect(replaceDocument).not.toHaveBeenCalled();
});

describe("who left while it was being sent", () => {
  async function leaveDuring(status: number, body?: object) {
    const { held, release } = hold();
    server.use(
      http.post("*/api/contacts/:id/merge", async () => {
        await held;
        return HttpResponse.json(body ?? { data: { id: bia.id, version: 9 } }, { status });
      }),
    );
    const { rerender } = open(beatriz);
    await screen.findByRole("region", { name: "Resultado" });
    await press("Unir cadastros");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Unir cadastros" }));
    await screen.findByText("Unindo…");
    return { release, rerender };
  }
  const leaveTo = (page: React.ReactNode) => (
    <>
      <ErasureWatch>{page}</ErasureWatch>
      <Toaster />
    </>
  );
  function ShowsBeatriz() {
    return <p>{useComparison(bia.id, beatriz.id).data?.compared[1].contact.name}</p>;
  }

  it("gets the confirmation also when the next page shows the person", async () => {
    const { release, rerender } = await leaveDuring(200);
    rerender(leaveTo(<ShowsBeatriz />));
    await screen.findByText("Beatriz Inventada");
    release();
    expect(await screen.findByText("Cadastros unidos.")).toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("is told what failed and why", async () => {
    const error = { code: "conflict", field: null, message: "Um dos cadastros mudou." };
    const { release, rerender } = await leaveDuring(409, { error });
    rerender(leaveTo("Outra página"));
    release();
    expect(await screen.findByText("Um dos cadastros mudou.")).toBeInTheDocument();
    expect(screen.getByText(/^“Unir cadastros” não foi feito\./)).toBeInTheDocument();
  });

  it("is told that nobody knows whether it was done, when the answer is lost", async () => {
    const { held, release } = hold();
    server.use(
      http.post("*/api/contacts/:id/anonymize", async () => {
        await held;
        return HttpResponse.error();
      }),
    );
    const { rerender } = open();
    await press("Anonimizar");
    await userEvent.type(await screen.findByLabelText(/^Digite/), "Bia Inventada");
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Anonimizar" }));
    await screen.findByText("Anonimizando…");
    rerender(leaveTo("Outra página"));
    release();
    expect(await screen.findByText(/^Não deu para confirmar se foi feito\./)).toBeInTheDocument();
    expect(screen.queryByText(/Bia/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument());
  });
});

it("says after the person left that a busy server did nothing", async () => {
  const { held, release } = hold();
  server.use(
    http.post("*/api/contacts/:id/anonymize", async () => {
      await held;
      return refuse(503, { code: "server_busy", message: "Muitos envios ao mesmo tempo." });
    }),
  );
  const { rerender } = open();
  await press("Anonimizar");
  await userEvent.type(await screen.findByLabelText(/^Digite/), "Bia Inventada");
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Anonimizar" }));
  await screen.findByText("Anonimizando…");
  rerender(
    <>
      <p>Outra página</p>
      <Toaster />
    </>,
  );
  release();
  expect(await screen.findByText("Muitos envios ao mesmo tempo.")).toBeInTheDocument();
  expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
});

describe("other tabs", () => {
  const otherTab = new BroadcastChannel("customer-erasure");

  it.each(["anonymized", "delivered"])("reloads a page that shows the person (%s)", async (reason) => {
    open(beatriz);
    await screen.findByRole("region", { name: "Resultado" });
    otherTab.postMessage({ id: bia.id, reason });
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", undefined));
  });

  it.each<[string, (client: QueryClient) => void]>([
    ["is kept", () => {}],
    ["left the cache", (client) => client.removeQueries({ queryKey: ["customers"] })],
    ["was read again without the person", (client) => client.setQueryData(["customers", "contacts"], [])],
  ])("reloads when an earlier page showed the person and its data %s", async (_, change) => {
    const { client } = open();
    client.setQueryData(["customers", "contacts"], [bia]);
    change(client);
    otherTab.postMessage({ id: bia.id, reason: "anonymized" });
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", undefined));
  });

  it.each([
    ["reloads", "lists files that stay, whose names may cite anyone", [{ file_name: "bia.pdf" }]],
    ["does not reload", "lists none", []],
  ])("%s when the preview of somebody else %s", async (outcome, _, kept_property_files) => {
    const { client } = open();
    client.setQueryData(["customers", "anonymization-preview", beatriz.id], { kept_property_files });
    otherTab.postMessage({ id: bia.id, reason: "anonymized" });
    if (outcome === "reloads") return waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", undefined));
    // The answer to the notice, in the tab that stays.
    await waitFor(() => expect(client.getQueryData(["customers", "anonymization-preview", beatriz.id])).toBeUndefined());
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("reloads when an earlier page showed commissions, which have the name of the buyer but not the id", async () => {
    const { client } = open();
    client.setQueryData(["finance", "commissions", "all", 1], { buyer_name: bia.name });
    otherTab.postMessage({ id: bia.id, reason: "anonymized" });
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", undefined));
  });

  describe.each([
    ["on Início", ["properties", "followed-deals"], (rows: unknown[]) => rows],
    ["in the record", ["properties", "record", "imovel", "followed-deals"], (rows: unknown[]) => ({ pages: [{ data: rows }], pageParams: [1] })],
  ])("after a captor saw the deals of others %s", (_, key, dataOf) => {
    it("reloads when one of them had a name, which comes without the id", async () => {
      const { client } = open();
      client.setQueryData(key, dataOf([{ customer_name: "Bia S." }]));
      otherTab.postMessage({ id: bia.id, reason: "anonymized" });
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", undefined));
    });

    it("does not reload when none had", async () => {
      const { client } = open();
      client.setQueryData(key, dataOf([{ customer_name: null }]));
      otherTab.postMessage({ id: bia.id, reason: "anonymized" });
      // The answer to the notice, in the tab that stays.
      await waitFor(() => expect(client.getQueryData(key)).toBeUndefined());
      expect(replaceDocument).not.toHaveBeenCalled();
    });
  });

  it("reloads when an earlier page showed the record of a departure, which has the name of the customer but not the id", async () => {
    const { client } = open();
    client.setQueryData(["customers", "departure-record", "mine", "one", "saida"], { deals: [{ customer_name: bia.name }] });
    otherTab.postMessage({ id: bia.id, reason: "delivered" });
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", undefined));
  });

  describe("with something typed", () => {
    const asks = () => !window.dispatchEvent(new Event("beforeunload", { cancelable: true }));
    function Typed() {
      useLeaveGuard(true, () => {});
      return null;
    }
    const openTyped = (page: React.ReactNode) => {
      const { client } = renderSignedIn(<ErasureWatch>{page}</ErasureWatch>, owner);
      client.setQueryData(["customers", "contact", bia.id], bia);
    };
    const lost = { warning: "O que você estava digitando ou enviando pode não ter sido salvo. Confira antes de repetir." };

    it.each(["anonymized", "delivered"])("is replaced without asking, and says that the text was lost (%s)", async (reason) => {
      openTyped(<Typed />);
      expect(asks()).toBe(true);
      otherTab.postMessage({ id: bia.id, reason });
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", lost));
      expect(asks()).toBe(false);
      // Each customer who leaves comes by itself: the second notice must not lose the sentence.
      otherTab.postMessage({ id: bia.id, reason });
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledTimes(2));
      expect(replaceDocument).toHaveBeenLastCalledWith("/", lost);
    });

    it("says it also of an open sheet", async () => {
      openTyped(<div data-dirty />);
      otherTab.postMessage({ id: bia.id, reason: "delivered" });
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", lost));
    });

    it("still asks after a merge, when nothing has to go", async () => {
      route.path = `/clientes/${bia.id}`;
      window.history.replaceState(null, "", route.path);
      onTestFinished(() => window.history.replaceState(null, "", "/"));
      openTyped(<Typed />);
      otherTab.postMessage({ id: bia.id, reason: "merged" });
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(`/clientes/${bia.id}`, undefined));
      expect(asks()).toBe(true);
    });

    it("says that the text of a sheet was lost when its record is merged from another tab", async () => {
      window.history.replaceState(null, "", `/clientes/${bia.id}`);
      onTestFinished(() => window.history.replaceState(null, "", "/"));
      openTyped(<div data-dirty />);
      otherTab.postMessage({ id: bia.id, reason: "merged" });
      await waitFor(() =>
        expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(`/clientes/${bia.id}`, { warning: "O que você digitou não foi salvo." }),
      );
    });

    describe("in a sheet of another customer, on a page left behind", () => {
      const openBeside = (start?: Person) =>
        renderSignedIn(
          <>
            <Activity mode="hidden"><div data-dirty /></Activity>
            <Actions start={start} />
          </>,
          owner,
        );

      it.each([
        [204, "/clientes", "Dados apagados. O que você digitou não foi salvo."],
        [404, "/clientes", "Não encontramos este cliente. Ele pode ter sido removido ou unido a outro cadastro. O que você digitou não foi salvo."],
      ])("says so after anonymizing, %i", async (status, path, warning) => {
        server.use(http.post("*/api/contacts/:id/anonymize", () => (status === 204 ? new HttpResponse(null, { status }) : refuse(status))));
        openBeside();
        await press("Anonimizar");
        const sheet = within(await screen.findByRole("dialog"));
        await userEvent.type(await sheet.findByLabelText(/^Digite/), bia.name);
        await userEvent.click(sheet.getByRole("button", { name: "Anonimizar" }));
        await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(path, { warning }));
      });

      it("says so after a merge", async () => {
        openBeside(beatriz);
        await screen.findByRole("region", { name: "Resultado" });
        await press("Unir cadastros");
        await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Unir cadastros" }));
        await waitFor(() =>
          expect(replaceDocument).toHaveBeenCalledExactlyOnceWith(`/clientes/${bia.id}`, { warning: "Cadastros unidos. O que você digitou não foi salvo." }),
        );
      });
    });

    it.each(["anonymized", "delivered"])("leaves alone a tab that never showed who left (%s)", async (reason) => {
      openTyped(<Typed />);
      // One for each customer and one for the deal.
      for (const id of [beatriz.id, deal.id]) {
        otherTab.postMessage({ id, reason });
        await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
      }
      expect(replaceDocument).not.toHaveBeenCalled();
      expect(asks()).toBe(true);
    });

    it.each([
      ["goes along with the person while it is on the screen", false],
      ["is not said again after it left the screen", true],
    ])("the notice %s", async (_, isGone) => {
      const page = (text: string) => <ErasureWatch><p>{text}</p><Toaster /></ErasureWatch>;
      const { rerender } = renderSignedIn(page("Esta página"), owner);
      act(() => forgetHere(departed, "Caio não faz mais parte da imobiliária."));
      await screen.findByText("Caio não faz mais parte da imobiliária.");
      if (isGone) act(() => void toast.dismiss());
      const before = route.path;
      onTestFinished(() => void (route.path = before));
      route.path = "/clientes";
      rerender(page("Outra página"));
      await waitFor(() =>
        expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", isGone ? undefined : "Caio não faz mais parte da imobiliária."),
      );
    });

    it.each([
      ["what was typed in a sheet", <div key="sheet" data-dirty />, undefined, { warning: "O que você digitou não foi salvo." }],
      [
        "it with the notice on the screen",
        <div key="sheet" data-dirty />,
        "Caio não faz mais parte da imobiliária.",
        { warning: "Caio não faz mais parte da imobiliária. O que você digitou não foi salvo." },
      ],
      ["that nobody knows what was being sent", <div key="sheet" data-dirty data-pending />, undefined, lost],
      ["nothing of a sheet that is closing", <div key="sheet" data-state="closed"><div data-dirty /></div>, undefined, undefined],
    ])("on leaving the page after somebody left the agency, says %s", async (_, sheet, notice, says) => {
      const page = (mode: "visible" | "hidden", text: string) => (
        <>
          <ErasureWatch>
            <Activity mode={mode}>{sheet}</Activity>
            <p>{text}</p>
          </ErasureWatch>
          <Toaster />
        </>
      );
      const { rerender } = renderSignedIn(page("visible", "Esta página"), owner);
      act(() => forgetHere(departed, notice));
      if (notice) await screen.findByText(notice);
      const before = route.path;
      onTestFinished(() => void (route.path = before));
      route.path = "/clientes";
      rerender(page("hidden", "Outra página"));
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", says));
      expect(screen.queryByText("Outra página")).not.toBeInTheDocument();
    });

    it("reads again and keeps the text when somebody left the agency, and reloads on leaving the page", async () => {
      const page = (text: string) => <ErasureWatch><Typed /><p>{text}</p></ErasureWatch>;
      const { client, rerender } = renderSignedIn(page("Esta página"), owner);
      client.setQueryData(["customers", "contact", bia.id], bia);
      otherTab.postMessage({ id: "", reason: "departed" });
      await waitFor(() => expect(client.getQueryData(["customers", "contact", bia.id])).toBeUndefined());
      expect(screen.getByText("Esta página")).toBeInTheDocument();
      expect(replaceDocument).not.toHaveBeenCalled();
      expect(asks()).toBe(true);
      // Staying would leave the person with nothing on the screen.
      let asked: boolean | undefined;
      replaceDocument.mockImplementation(() => void (asked = asks()));
      // Next keeps the earlier pages hidden, with the text of who left.
      const before = route.path;
      onTestFinished(() => void (route.path = before));
      route.path = "/clientes";
      rerender(page("Outra página"));
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledOnce());
      expect(asked).toBe(false);
    });

    it.each([
      ["mine", "delivered"],
      ["mine", "anonymized"],
      ["members", "delivered"],
      ["members", "anonymized"],
    ])("leaves alone a tab that only read the list of departures (%s, %s)", async (side, reason) => {
      const { client } = renderSignedIn(<ErasureWatch><Typed /></ErasureWatch>, owner);
      client.setQueryData(["customers", "departure-record", side, "list", 1], { data: [], meta: { total: 0 } });
      otherTab.postMessage({ id: bia.id, reason });
      await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
      expect(replaceDocument).not.toHaveBeenCalled();
      expect(asks()).toBe(true);
      client.setQueryData(["customers", "departure-record", side, "one", "saida"], { deals: [{ customer_name: bia.name }] });
      otherTab.postMessage({ id: bia.id, reason });
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", lost));
    });

    it("says that the recovery codes left the screen", async () => {
      openTyped(<RecoveryCodes codes={["codigo-de-teste"]} onDone={() => {}} />);
      otherTab.postMessage({ id: bia.id, reason: "delivered" });
      await waitFor(() =>
        expect(replaceDocument).toHaveBeenCalledWith("/", {
          warning: `${lost.warning} Os códigos de recuperação saíram da tela. Se você não os guardou, desative e ative de novo para gerar outros.`,
        }),
      );
    });
  });

  it.each(["party_added", "party_removed", "party_role_changed"])(
    "reloads when an earlier page showed a history with %s, which has a name but not the id",
    async (kind) => {
      const { client } = open();
      client.setQueryData(["customers", "timeline", "deal", deal.id], [{ change: { kind, name: bia.name } }]);
      otherTab.postMessage({ id: bia.id, reason: "anonymized" });
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", undefined));
    },
  );

  it("reloads when the person was merged into who is erased later, whom this tab never showed", async () => {
    const { client } = open();
    client.setQueryData(["customers", "contact", beatriz.id], beatriz);
    otherTab.postMessage({ id: beatriz.id, reason: "merged" });
    await waitFor(() => expect(client.getQueryData(["customers", "contact", beatriz.id])).toBeUndefined());
    expect(replaceDocument).not.toHaveBeenCalled();
    otherTab.postMessage({ id: bia.id, reason: "anonymized" });
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", undefined));
  });

  it("only forgets what is kept when this tab never showed the person", async () => {
    const { client } = open();
    client.setQueryData(["customers", "contact", beatriz.id], beatriz);
    client.setQueryData(["finance", "commission-count"], 2);
    otherTab.postMessage({ id: bia.id, reason: "anonymized" });
    await waitFor(() => expect(client.getQueryData(["customers", "contact", beatriz.id])).toBeUndefined());
    expect(client.getQueryData(["finance", "commission-count"])).toBe(2);
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("opens the next page as a new document, without showing the old ones", async () => {
    const { client, rerender } = open();
    client.setQueryData(["customers", "contact", beatriz.id], beatriz);
    otherTab.postMessage({ id: bia.id, reason: "anonymized" });
    await waitFor(() => expect(client.getQueryData(["customers", "contact", beatriz.id])).toBeUndefined());
    route.path = "/clientes";
    rerender(<ErasureWatch>Bia Inventada</ErasureWatch>);
    expect(screen.queryByText("Bia Inventada")).not.toBeInTheDocument();
    expect(replaceDocument).toHaveBeenCalledOnce();
  });

  it("is not disturbed by a merge that keeps the person it shows", async () => {
    const heard = new Promise((resolve) => (otherTab.onmessage = ({ data }) => resolve(data)));
    open(beatriz);
    await screen.findByRole("region", { name: "Resultado" });
    await press("Unir cadastros");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Unir cadastros" }));
    expect(await heard).toEqual({ id: beatriz.id, reason: "merged" });
    otherTab.onmessage = null;
  });

  it("refreshes a page that shows the discarded record, without reloading it", async () => {
    const { client } = open(beatriz);
    await screen.findByRole("region", { name: "Resultado" });
    client.setQueryData(["customers", "contact", beatriz.id], beatriz);
    client.setQueryData(["finance", "commissions", "all", 1], { buyer_name: beatriz.name });
    otherTab.postMessage({ id: beatriz.id, reason: "merged" });
    await waitFor(() => expect(client.getQueryData(["customers", "contact", beatriz.id])).toBeUndefined());
    expect(client.getQueryData(["finance", "commissions", "all", 1])).toBeUndefined();
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("reloads the page of the discarded record itself", async () => {
    window.history.replaceState(null, "", `/clientes/${beatriz.id}`);
    open();
    otherTab.postMessage({ id: beatriz.id, reason: "merged" });
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith(`/clientes/${beatriz.id}`, undefined));
    window.history.replaceState(null, "", "/");
  });

  it("is told also when a second try finds nobody, because the first answer was lost", async () => {
    server.use(http.post("*/api/contacts/:id/anonymize", () => refuse(404)));
    const heard = new Promise((resolve) => (otherTab.onmessage = ({ data }) => resolve(data)));
    open();
    await press("Anonimizar");
    await userEvent.type(await screen.findByLabelText(/^Digite/), "Bia Inventada");
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Anonimizar" }));
    expect(await heard).toEqual({ id: bia.id, reason: "anonymized" });
    expect(replaceDocument).toHaveBeenCalledWith("/clientes", { warning: expect.stringContaining("Não encontramos") });
    otherTab.onmessage = null;
  });

  it("is told when a person is erased here", async () => {
    const heard = new Promise((resolve) => (otherTab.onmessage = ({ data }) => resolve(data)));
    open();
    await press("Anonimizar");
    await userEvent.type(await screen.findByLabelText(/^Digite/), "Bia Inventada");
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Anonimizar" }));
    expect(await heard).toEqual({ id: bia.id, reason: "anonymized" });
    otherTab.onmessage = null;
  });
});
