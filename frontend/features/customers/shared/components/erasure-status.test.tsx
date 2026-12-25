import { waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ErasureRequest } from "../api/use-erasures";
import { erasedItem, ErasureStatus, whileRented } from "./erasure-status";
import { member, renderSignedIn, serveMembers } from "./test-support";

const request: ErasureRequest = {
  id: "pedido",
  status: "open",
  is_contact_removed: false,
  is_only_agency_copy: false,
  contact_id: "bia",
  contact_name: "Bia Inventada",
  broker_id: "caio",
  requested_by_id: "ana",
  created_at: "2026-12-29T15:00:00Z",
  contest_until: "2027-01-03",
  can_contest: false,
  can_attach: false,
  attach_needs_password: false,
  can_cancel: false,
  can_open_document: false,
  can_answer_closing: false,
  closings: [],
  is_late: false,
  nobody_can_answer: false,
  waits_for_answer: false,
  waits_for_property_copy: false,
};
const contested = { contested_at: "2027-01-01T15:00:00Z", attach_until: "2027-01-13" };
const attached = { attached_at: "2027-01-02T01:00:00Z", attached_by_id: "ana" };

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-03T23:00:00-03:00") });
  serveMembers([member("ana", "Ana Exemplo"), member("caio", "Caio Teste")]);
});
afterEach(() => vi.useRealTimers());

async function shows(over: Partial<ErasureRequest>, isBroker: boolean, text: string) {
  const { container } = renderSignedIn(
    <ErasureStatus request={{ ...request, ...over }} isBroker={isBroker} />,
    ["customer:read", ...(isBroker ? [] : ["customer:manage"])],
    "agency",
  );
  await waitFor(() => expect(container).toHaveTextContent(text));
  return container;
}

describe("status of a request to erase", () => {
  it("has no term once the customer left with the broker, only the copy of the agency", async () => {
    const copy = { is_only_agency_copy: true };
    const text = "O cliente saiu com Caio Teste. Este pedido apaga só a cópia que ficou na imobiliária";
    const container = await shows({ ...copy, ...contested, contest_until: "2027-01-01" }, false, `${text}.`);
    expect(container).not.toHaveTextContent(/anexar|contest/i);
    await shows({ ...copy, waits_for_answer: true }, false, `${text}.`);
    await shows(copy, true, `${text}.`);
    await shows({ ...copy, kept_by: "deal", retained_until: "2031-02-03" }, false, "Um negócio fechado guarda estes dados.");
  });

  it("waits for the copy of a property that left, and promises no day", async () => {
    const waits = { waits_for_property_copy: true };
    const text =
      "Este pedido espera. A imobiliária guarda a única cópia de um imóvel que saiu com um corretor. Os dados são apagados depois que a cópia para o corretor for feita. Pode demorar se o imóvel tiver uma locação em vigor.";
    const nothingToDo = `${text} Você não precisa fazer nada.`;
    expect(await shows({ ...waits, contest_until: "2027-01-01" }, false, nothingToDo)).not.toHaveTextContent("em breve");
    const early = await shows(waits, false, `${nothingToDo}Caio Teste pode contestar até o fim do dia 03/01/2027.`);
    expect(early).not.toHaveTextContent("depois dessa data");
    // Something is asked of the reader.
    const asks = await shows({ ...waits, ...contested }, false, "Anexe o pedido escrito da pessoa até o fim do dia 13/01/2027");
    expect(asks).toHaveTextContent(text);
    expect(asks).not.toHaveTextContent("Você não precisa fazer nada.");
    // These say for how long by themselves.
    const kept = await shows({ ...waits, kept_by: "deal", retained_until: "2031-02-03" }, false, "Um negócio fechado guarda");
    expect(kept).not.toHaveTextContent("cópia");
    const rented = await shows({ ...waits, kept_by: "rental_in_force" }, false, "Uma locação em vigor guarda estes dados.");
    expect(rented).not.toHaveTextContent("cópia");
  });

  it("does not announce an erasure while a question waits", async () => {
    const { container } = renderSignedIn(
      <ErasureStatus request={{ ...request, contest_until: "2027-01-01", waits_for_answer: true }} isBroker={false} />,
      ["customer:read"],
      "agency",
    );
    expect(container).toBeEmptyDOMElement();
  });

  it.each<[string, Partial<ErasureRequest>, string, string]>([
    [
      "waits for the contest, also on the last day",
      {},
      "Você pode contestar até o fim do dia 03/01/2027. Nada é apagado antes disso. Se não contestar",
      "Caio Teste pode contestar até o fim do dia 03/01/2027. Nada é apagado antes disso. Sem contestação",
    ],
    [
      "has the document already",
      attached,
      "já foi anexado por Ana Exemplo em 01/01/2027. Com ele, os dados são apagados mesmo se você contestar.",
      "Pedido escrito anexado por Ana Exemplo em 01/01/2027. Os dados são apagados depois de 03/01/2027, mesmo com",
    ],
    [
      "was contested and waits for the document",
      contested,
      "Você contestou em 01/01/2027. A imobiliária pode anexar o pedido escrito da pessoa até o fim do dia 13/01/2027.",
      "Caio Teste contestou em 01/01/2027. Anexe o pedido escrito da pessoa até o fim do dia 13/01/2027, ou cancele.",
    ],
    [
      "was contested and has the document",
      { ...contested, ...attached },
      "Você contestou em 01/01/2027. O pedido escrito foi anexado por Ana Exemplo em 01/01/2027. Os dados são apagados depois de 03/01/2027",
      "Caio Teste contestou em 01/01/2027. O pedido escrito foi anexado por Ana Exemplo",
    ],
  ])("says to each side that it %s", async (_, over, toBroker, toAgency) => {
    (await shows(over, true, toBroker)).remove();
    await shows(over, false, toAgency);
  });

  it.each<[string, Partial<ErasureRequest>, string]>([
    ["a closed deal keeps the data", { kept_by: "deal", retained_until: "2031-03-10", ...contested }, "Um negócio fechado guarda estes dados. Eles só podem ser apagados a partir de 10/03/2031."],
    ["nobody contested in time", { contest_until: "2027-01-02" }, "O prazo terminou. Os dados serão apagados em breve."],
    [
      "the document came and the term is over",
      { contest_until: "2027-01-02", ...contested, ...attached },
      "O prazo terminou. Os dados serão apagados em breve.",
    ],
    [
      "the document did not come in time",
      { ...contested, contest_until: "2026-12-20", attach_until: "2027-01-02" },
      "O prazo para anexar terminou. O pedido vai ser encerrado, e nada será apagado.",
    ],
  ])("says that %s", async (_, over, text) => {
    await shows(over, false, text);
  });

  it("does not say what keeps the data, nor that the erasure is near, to who does not manage the agency", async () => {
    const kept = "A conta ainda precisa guardar estes dados. Eles só podem ser apagados a partir de 10/03/2031.";
    const container = await shows({ retained_until: "2031-03-10" }, true, kept);
    expect(container).not.toHaveTextContent(/negócio|locação/);
    const over = "O prazo terminou. Os dados são apagados quando nada mais obrigar a guardá-los.";
    expect(await shows({ contest_until: "2027-01-02" }, true, over)).not.toHaveTextContent("em breve");
  });

  it("says that a rental that ended keeps the data, and not a deal", async () => {
    const kept = { kept_by: "ended_rental", retained_until: "2031-03-10" } as const;
    const container = await shows(kept, false, "Uma locação encerrada guarda estes dados. Eles só podem ser apagados a partir de 10/03/2031.");
    expect(container).not.toHaveTextContent("negócio");
  });

  it.each<[string, Partial<ErasureRequest>, string]>([
    ["the term runs", {}, "contestar até o fim do dia 03/01/2027."],
    ["the document came", attached, "anexado por Ana Exemplo em 01/01/2027."],
    ["it was contested", { ...contested, ...attached }, "O pedido escrito foi anexado por Ana Exemplo em 01/01/2027."],
    ["the term is over", { contest_until: "2027-01-02" }, whileRented],
    ["a deal keeps it too", { retained_until: "2031-03-10" }, whileRented],
    ["the customer left with the broker", { is_only_agency_copy: true }, "Este pedido apaga só a cópia que ficou na imobiliária."],
  ])("promises no erasure and no date while a rental lasts, when %s", async (_, over, text) => {
    for (const isBroker of [true, false]) {
      const container = await shows({ ...over, kept_by: "rental_in_force" }, isBroker, text);
      expect(container).toHaveTextContent(/^Uma locação em vigor guarda estes dados\. Nada é apagado enquanto ela durar\./);
      expect(container).not.toHaveTextContent(/são apagados|serão apagados|em breve|a partir de|negócio/);
      container.remove();
    }
  });

  it("never says that data will be erased while the document may still come", async () => {
    const text = (await shows({ ...contested, contest_until: "2027-01-02" }, true, "Se não anexar, nada é apagado."))
      .textContent;
    expect(text).not.toContain("O prazo terminou");
  });

  it("names what is erased", () => {
    expect(erasedItem({})).toBe("todos os dados do cliente");
    expect(erasedItem({ block: "document" })).toBe("CPF ou CNPJ");
    expect(erasedItem({ document_id: "arquivo" })).toBe("um arquivo");
    expect(erasedItem({ document_id: "arquivo", document_kind: "proof_of_income" })).toBe(
      "um arquivo (Comprovante de renda)",
    );
  });
});
