import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createRef } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { ana, renderSignedIn } from "@/features/customers/shared/components/test-support";
import { ApiError } from "@/lib/api/client";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import type { MonthChange, MonthDetail } from "../schemas/month";
import { MonthChanges, MonthDetails, MonthRow, type MonthWrites } from "./month-details";
import { january, paid, receipt } from "./month-test-support";

const headingRef = createRef<HTMLHeadingElement>();
const onOpen = vi.fn();
const writes = {
  useContract: vi.fn(async () => {}),
  dismiss: vi.fn(async () => {}),
  undoDismissal: vi.fn(async () => {}),
  remove: vi.fn(async () => {}),
} satisfies MonthWrites;

beforeEach(() => {
  vi.clearAllMocks();
});

const open = (month: MonthDetail, changes: MonthChange[] = [], permissions?: string[]) =>
  renderSignedIn(
    <>
      <h3 ref={headingRef} tabIndex={-1}>
        Meses
      </h3>
      <ul>
        <MonthRow month={month} isOpen onToggle={() => {}}>
          <MonthDetails month={month} writes={writes} headingRef={headingRef} onOpen={onOpen} />
          <MonthChanges month={month} changes={changes} writes={writes} headingRef={headingRef} />
        </MonthRow>
      </ul>
      <Toaster />
    </>,
    permissions,
  );
const region = () => screen.getByRole("region", { name: "Janeiro de 2027" });
const buttons = () =>
  within(region())
    .queryAllByRole("button")
    .map(({ textContent }) => textContent?.replace(" de janeiro de 2027", "").trim())
    .filter((text) => !text?.startsWith("De onde vêm os valores"));
const value = (label: string) => screen.queryByText(label, { selector: "dt" })?.nextElementSibling?.textContent;

it("says the situation in the name of the row", () => {
  open(january({ situation: "late", daysLate: 12, missing: 100_000, received: 150_000 }));
  expect(screen.getByRole("button", { expanded: true })).toHaveAccessibleName(
    "Janeiro de 2027 Em atraso R$ 2.500,00 · venceu em 10/02/2027 Há 12 dias. Faltam R$ 1.000,00",
  );
});

describe("writing to the tenant of a late month", () => {
  const late = { situation: "late", daysLate: 12 } as const;

  it("asks each one, without saying that the rent is late nor how much it is", async () => {
    open(
      january({
        ...late,
        lateTenants: [
          { id: "davi", type: "person", name: "Davi Modelo", phone: "+5562999990002" },
          { id: "loja", type: "company", name: "Loja Inventada", phone: "+5562999990003" },
        ],
      }),
    );
    const link = await screen.findByRole("link", { name: "Escrever no WhatsApp: Davi Modelo (abre em nova aba)" });
    const address = new URL(link.getAttribute("href")!);
    expect(address.origin + address.pathname).toBe("https://wa.me/5562999990002");
    expect(address.searchParams.get("text")).toBe(
      `Olá, Davi! Aqui é ${ana.name}. Podemos conferir o pagamento do aluguel de janeiro de 2027? Se já pagou, me mande o comprovante, por favor.`,
    );
    expect(link.closest("li")).toHaveTextContent("Davi Modelo (62) 99999-0002");
    expect(within(region()).getAllByRole("link")).toHaveLength(2);
    expect(link).toHaveAccessibleDescription(
      "A conversa abre com o texto pronto: leia antes de enviar. Evite mandar à noite, aos domingos e em feriados.",
    );
  });

  it.each([
    ["company", "Loja Inventada"],
    ["person", "   "],
    ["person", "D"],
    ["person", "D. Modelo"],
  ] as const)("calls nobody by a name that is not a first name (%s, %j)", async (type, name) => {
    open(january({ ...late, lateTenants: [{ id: "davi", type, name, phone: "+5562999990002" }] }));
    const link = await screen.findByRole("link", { name: /^Escrever no WhatsApp/ });
    expect(new URL(link.getAttribute("href")!).searchParams.get("text")).toMatch(/^Olá! Aqui é /);
  });

  it("is not there without somebody to write to", async () => {
    const { client } = open(january(late));
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(within(region()).queryByRole("link")).not.toBeInTheDocument();
    expect(within(region()).queryByText(/Evite mandar/)).not.toBeInTheDocument();
  });
});

describe("the buttons of a month", () => {
  it("shows three, the next thing to do first, and the others when asked", async () => {
    open(january());
    expect(buttons()).toEqual(["Registrar recebimento", "Registrar repasse", "Registrar desconto", "Mais ações"]);
    await userEvent.click(within(region()).getByRole("button", { name: /^Mais ações/ }));
    expect(buttons().slice(4)).toEqual(["Mudar valores do mês", "Dispensar o mês"]);
    await userEvent.click(within(region()).getByRole("button", { name: /^Registrar repasse/ }));
    expect(onOpen).toHaveBeenCalledExactlyOnceWith("transfer", expect.any(HTMLElement));
  });

  it("keeps the receipt of a paid month, for a penalty, among the other actions", async () => {
    open(paid({ actions: ["receipt", "transfer"] }));
    expect(buttons()).toEqual(["Registrar repasse", "Mais ações"]);
    await userEvent.click(within(region()).getByRole("button", { name: /^Mais ações/ }));
    expect(buttons()).toEqual(["Registrar repasse", "Mais ações", "Registrar recebimento"]);
  });

  it("shows none to who only reads", () => {
    open(january({ actions: [] }));
    expect(buttons()).toEqual([]);
  });
});

it("says the amounts of each way", () => {
  const { unmount } = open(
    january({ missing: 100_000, received: 150_000, earnedFee: 15_000, toTransfer: 135_000, transferOn: "2027-02-15" }),
  );
  expect(value("Recebido")).toBe("R$ 1.500,00");
  expect(value("Falta receber")).toBe("R$ 1.000,00");
  expect(value("Taxa de administração")).toBe("R$ 250,00Já descontada: R$ 150,00");
  expect(value("A repassar")).toBe("R$ 1.350,00até 15/02/2027");
  expect(value("Repassado")).toBeUndefined();
  unmount();
  open(january({ way: "direct", situation: "late", daysLate: 2 }));
  expect(value("Falta pagar")).toBe("R$ 2.500,00");
  expect(screen.getByText("Confirme com o proprietário se o aluguel foi pago.")).toBeInTheDocument();
});

it.each([
  ["late", january({ situation: "late", daysLate: 12, missing: 240_000, late: 97_143 }), "R$ 971,43Pelo contrato"],
  ["with the contract covered", january({ missing: 142_857 }), undefined],
  ["paid to the landlord", january({ way: "direct", situation: "late", daysLate: 12, late: 5_000 }), undefined],
])("asks only for what is missing by the contract in a month to check: %s", (_, month, text) => {
  open({ ...month, isToCheck: true });
  expect(value(month.way === "direct" ? "Falta pagar" : "Falta receber")).toBe(text);
});

it("keeps on sight what asks for something, and closes what explains it", async () => {
  open(
    paid({
      amounts: { rent: 200_000, condominium: 30_000, propertyTax: 20_000, fee: 25_000 },
      deducted: 10_000,
      returned: 5_000,
      paidInExcess: 7_000,
      lateCharges: 2_000,
    }),
  );
  const shown = () => within(region()).getAllByRole("term").map(({ textContent }) => textContent);
  const onSight = ["Valor do mês", "Vencimento", "Recebido", "Multa e juros", "A repassar", "Pago a mais"];
  expect(shown()).toEqual(onSight);
  const fold = within(region()).getByRole("button", { name: /^De onde vêm os valores/ });
  const inside = ["Aluguel", "Condomínio", "IPTU", "Taxa de administração", "Descontos do repasse", "Devolvido ao inquilino"];
  expect(fold).toHaveTextContent(`De onde vêm os valores em janeiro de 2027 ${inside.join(" · ")}`);
  await userEvent.click(fold);
  expect(shown()).toEqual([...onSight, ...inside]);
  expect(fold).toHaveFocus();
});

it("says that the contract changed after what is missing and before the button that records", () => {
  const byContract = { rent: 107_143, condominium: null, propertyTax: null, fee: 10_714, total: 107_143 };
  open(january({ situation: "late", daysLate: 12, missing: 240_000, received: 10_000, late: 97_143, isToCheck: true, byContract }));
  const inOrder = [
    screen.getByText("Falta receber", { selector: "dt" }),
    screen.getByText(/^Pelo contrato, este mês seria/),
    screen.getByRole("button", { name: /^Registrar recebimento/ }),
    screen.getByRole("button", { name: /^De onde vêm os valores/, expanded: false }),
  ];
  for (const [index, element] of inOrder.slice(1).entries()) {
    expect(inOrder[index]!.compareDocumentPosition(element) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  }
});

it("says what somebody who left the rental received", () => {
  const landlords = [
    { id: "bia", name: "Bia Inventada", transferred: 50_000, isLandlord: true },
    { id: "caio", name: "Caio Exemplo", transferred: 100_000, isLandlord: false },
  ];
  open(paid({ transferred: 150_000, toTransfer: 75_000, landlords }));
  expect(value("Repassado")).toBe("R$ 1.500,00R$ 1.000,00 para Caio Exemplo, que saiu da locação");
});

it("uses the fee of the contract when only the fee changed", async () => {
  const month = paid({ byContract: { ...paid().amounts, fee: 30_000, total: 250_000 } });
  open(month);
  expect(
    screen.getByText("Pelo contrato, a taxa deste mês seria R$ 300,00. Aqui está R$ 250,00."),
  ).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: /^Usar este valor/ }));
  const question = await screen.findByRole("alertdialog", { name: "Usar os valores do contrato neste mês?" });
  expect(question).toHaveTextContent("a taxa deste mês seria R$ 300,00");
  await userEvent.click(within(question).getByRole("button", { name: "Usar este valor" }));
  expect(await screen.findByText("Valor do mês alterado.")).toBeInTheDocument();
  expect(writes.useContract).toHaveBeenCalledExactlyOnceWith(month);
  await waitFor(() => expect(screen.getByRole("button", { expanded: true })).toHaveFocus());
});

it.each<[string, Partial<MonthDetail>, string]>([
  ["the contract is covered", { missing: 142_857, received: 107_143 }, "Usar este valor"],
  ["the month is paid whole, with a transfer to do", paid(), "Usar este valor"],
  ["something is missing also by the contract", { missing: 142_858, received: 107_142 }, "Registrar recebimento"],
  ["the contract is covered, and the person only records", { missing: 0, toTransfer: 1, actions: ["transfer"] }, "Registrar repasse"],
])("puts first, in a month to check, what is next: %s", (_, changes, name) => {
  const byContract = { rent: 107_143, condominium: null, propertyTax: null, fee: 10_714, total: 107_143 };
  open(january({ ...changes, isToCheck: true, byContract }));
  const main = within(region()).getAllByRole("button").filter(({ dataset }) => dataset.variant === "default");
  expect(main.map(({ textContent }) => textContent)).toEqual([expect.stringMatching(new RegExp(`^${name}`))]);
});

it("asks to leave without rent a month that the contract does not have, with no word of a transfer in the second way", async () => {
  const byContract = { rent: 0, condominium: null, propertyTax: null, fee: 0, total: 0 };
  open(paid({ way: "direct", byContract }));
  await userEvent.click(screen.getByRole("button", { name: /^Usar este valor/ }));
  const question = await screen.findByRole("alertdialog", { name: "Deixar este mês sem aluguel?" });
  expect(question).toHaveTextContent("A taxa é calculada de novo. O que você já registrou continua.");
  expect(question).not.toHaveTextContent("repasse");
});

it("dismisses a month and lands on its row", async () => {
  open(january({ actions: ["dismissal"] }));
  await userEvent.click(screen.getByRole("button", { name: /^Dispensar o mês/ }));
  const question = await screen.findByRole("alertdialog", { name: "Dispensar o aluguel de janeiro de 2027?" });
  await userEvent.click(within(question).getByRole("button", { name: "Dispensar" }));
  expect(await screen.findByText("Mês dispensado.")).toBeInTheDocument();
  expect(writes.dismiss).toHaveBeenCalledOnce();
  await waitFor(() => expect(screen.getByRole("button", { expanded: true })).toHaveFocus());
});

it.each([
  ["no answer", new TypeError("Failed to fetch"), "Verifique sua conexão e confira na locação antes de repetir."],
  ["a failure of the server", new ApiError(new Response(null, { status: 500 }), undefined), "Confira na locação antes de repetir."],
])("does not call it a failure when nobody knows whether it was saved: %s", async (_, error, next) => {
  writes.undoDismissal.mockRejectedValueOnce(error);
  open(january({ situation: "dismissed", actions: ["undoDismissal"] }));
  await userEvent.click(screen.getByRole("button", { name: /^Desfazer dispensa/ }));
  expect(await screen.findByText(`Não deu para confirmar se a mudança foi feita. ${next}`)).toBeInTheDocument();
  expect(screen.queryByText("O mês voltou a valer.")).not.toBeInTheDocument();
  // It stays until somebody closes it, or until another try has its answer.
  expect(screen.getByRole("button", { name: "Fechar" })).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: /^Desfazer dispensa/ }));
  expect(await screen.findByText("O mês voltou a valer.")).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument());
});

// The first may reach the server after its answer was given up, and be what refuses the second.
it("still says that it may have been saved when the next try is refused", async () => {
  const stale = new ApiError(new Response(null, { status: 409 }), { error: { code: "conflict", message: "Mudou." } });
  writes.undoDismissal.mockRejectedValueOnce(new TypeError("Failed to fetch")).mockRejectedValueOnce(stale);
  open(january({ situation: "dismissed", actions: ["undoDismissal"] }));
  for (const times of [1, 2]) {
    await userEvent.click(await screen.findByRole("button", { name: /^Desfazer dispensa/ }));
    await waitFor(() => expect(writes.undoDismissal).toHaveBeenCalledTimes(times));
    expect(await screen.findByText(/^Não deu para confirmar se a mudança foi feita\./)).toBeInTheDocument();
  }
  expect(await screen.findByRole("button", { name: /^Desfazer dispensa/ })).toBeInTheDocument();
  expect(screen.queryByText(/não foi salva/)).not.toBeInTheDocument();
});

it("undoes a dismissal and lands on the row of the month", async () => {
  open(january({ situation: "dismissed", actions: ["undoDismissal"] }));
  await userEvent.click(screen.getByRole("button", { name: /^Desfazer dispensa/ }));
  expect(await screen.findByText("O mês voltou a valer.")).toBeInTheDocument();
  expect(writes.undoDismissal).toHaveBeenCalledOnce();
  expect(screen.getByRole("button", { expanded: true })).toHaveFocus();
});

describe("a transfer above what there was", () => {
  const redo = "Se o proprietário devolver, remova o repasse. Se uma parte ficou com ele, registre de novo só essa parte.";
  const advanced = january({ advanced: 225_000, transferred: 225_000 });

  it("says how to put it right when the landlord gives it back", () => {
    open(advanced);
    expect(screen.getByText(redo)).toBeInTheDocument();
  });

  it.each([
    ["nothing was advanced", { advanced: 0 }],
    ["it was a deduction, with no transfer to remove", { transferred: 0 }],
    ["the person only reads", { actions: [] }],
    ["the property was erased, and nothing new can be recorded", { actions: ["removeRecord"] }],
    [
      "who received it left the rental, and could not be chosen again",
      { landlords: [{ id: "bia", name: "Bia Inventada", transferred: 225_000, isLandlord: false }] },
    ],
  ] satisfies [string, Partial<MonthDetail>][])("does not when %s", (_, changes) => {
    open({ ...advanced, ...changes });
    expect(screen.queryByText(redo)).not.toBeInTheDocument();
  });
});

describe("the records of a month", () => {
  it("does not remove while the question leaves after Cancelar", async () => {
    holdLeavingSheets();
    open(january(), [receipt()]);
    await userEvent.click(screen.getByRole("button", { name: /^Remover este recebimento/ }));
    const question = within(await screen.findByRole("alertdialog"));
    await userEvent.click(question.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(question.getByRole("button", { name: "Remover" }));
    expect(writes.remove).not.toHaveBeenCalled();
  });

  it("removes one, and says what it was", async () => {
    const record = receipt();
    open(january(), [record]);
    await userEvent.click(
      screen.getByRole("button", { name: "Remover este recebimento, R$ 1.500,00, de 10/02/2027" }),
    );
    const question = await screen.findByRole("alertdialog", { name: "Remover este recebimento?" });
    expect(question).toHaveTextContent("Isso não mexe no dinheiro. A taxa e o repasse são calculados de novo.");
    await userEvent.click(within(question).getByRole("button", { name: "Remover" }));
    expect(await screen.findByText("Registro removido.")).toBeInTheDocument();
    expect(writes.remove).toHaveBeenCalledExactlyOnceWith(expect.anything(), record);
    await waitFor(() => expect(within(region()).getByRole("listitem")).toHaveFocus());
  });

  it("says the penalty too, and nothing of a transfer in the second way", async () => {
    open(january({ way: "direct" }), [receipt({ lateCharges: 26_000 })]);
    await userEvent.click(screen.getByRole("button", { name: /^Remover este pagamento/ }));
    const question = await screen.findByRole("alertdialog", { name: "Remover este pagamento?" });
    expect(question).toHaveTextContent("R$ 1.500,00 e R$ 260,00 de multa e juros, de 10/02/2027.");
    expect(question).toHaveTextContent("A taxa é calculada de novo.");
    expect(question).not.toHaveTextContent("repasse");
  });

  const finances = ["finance:access"];
  const alsoThere = "Se você já lançou a taxa no Financeiro, confira lá também.";
  const fee = receipt({ kind: "fee", reason: "administration" });
  const direct = january({ way: "direct" });

  it.each([
    ["a receipt", january(), receipt()],
    ["the administration fee", direct, fee],
  ])("reminds who sees Financeiro of the fee entered there, when removing %s", async (_, month, record) => {
    open(month, [record], finances);
    await userEvent.click(screen.getByRole("button", { name: /^Remover est/ }));
    expect(await screen.findByRole("alertdialog")).toHaveTextContent(alsoThere);
  });

  it.each([
    ["the person has no Financeiro", january(), receipt(), []],
    ["the month has no fee", january({ amounts: { ...january().amounts, fee: 0 } }), receipt(), finances],
    ["it is a transfer", january(), receipt({ kind: "transfer" }), finances],
    ["it is the brokerage", direct, { ...fee, reason: "brokerage" as const }, finances],
  ])("does not speak of Financeiro when %s", async (_, month, record, permissions) => {
    open(month, [record], permissions);
    await userEvent.click(screen.getByRole("button", { name: /^Remover est/ }));
    expect(await screen.findByRole("alertdialog")).not.toHaveTextContent("Financeiro");
  });

  it("says in the question why one that was returned stays, with only a way out", async () => {
    const message = "Parte deste valor já foi devolvida ao inquilino. Remova a devolução antes.";
    writes.remove.mockRejectedValueOnce(
      new ApiError(new Response(null, { status: 409 }), { error: { code: "refused", field: null, message } }),
    );
    open(january(), [receipt()]);
    const button = screen.getByRole("button", { name: /^Remover este recebimento/ });
    await userEvent.click(button);
    const question = within(await screen.findByRole("alertdialog", { name: "Remover este recebimento?" }));
    await userEvent.click(question.getByRole("button", { name: "Remover" }));
    expect(await question.findByText(message)).toHaveFocus();
    expect(question.getAllByRole("button").map(({ textContent }) => textContent)).toEqual(["Fechar"]);
    await userEvent.click(question.getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(button).toHaveFocus());
  });

  it("keeps a removed one, in words, without a button", () => {
    open(january(), [receipt({ isRemoved: true, author: null })]);
    const row = within(region()).getByRole("listitem");
    expect(row).toHaveTextContent("Removido Recebido · R$ 1.500,00 · 10/02/2027por autor não disponível");
    expect(within(row).queryByRole("button")).not.toBeInTheDocument();
  });
});
