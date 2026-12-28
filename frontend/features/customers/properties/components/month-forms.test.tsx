import { QueryClientProvider, useQuery, type QueryClient } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { FormSheet, SheetPage } from "@/components/shared/form-sheet";
import { useAccessWatch } from "@/components/shared/use-access-watch";
import { useErasedRecord } from "@/components/shared/use-refused-record";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { ApiError } from "@/lib/api/client";
import { currentUserKey } from "@/lib/session";
import type { ControlStart, MonthDetail, RecordKind } from "../schemas/month";
import { MonthAmountsForm, MonthRecordForm, RentalControlForm } from "./month-forms";
import { january, paid } from "./month-test-support";

let save: ReturnType<typeof vi.fn<(...sent: unknown[]) => Promise<unknown>>>;
const onSaved = vi.fn();
const readAgain = vi.fn<() => Promise<MonthDetail>>();
const shared = { onSaved, onReload: async () => {} };

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2027-02-22T15:00:00Z"), toFake: ["Date"] });
  save = vi.fn(async () => {});
  onSaved.mockReset();
  readAgain.mockReset();
});
afterEach(() => {
  vi.useRealTimers();
});

const show = (form: React.ReactNode, permissions?: string[]) =>
  renderSignedIn(
    <>
      <FormSheet title="Mês" open onOpenChange={() => {}}>
        {form}
      </FormSheet>
      <Toaster />
    </>,
    permissions,
  );
const record = (kind: RecordKind, month: MonthDetail, permissions?: string[]) =>
  show(<MonthRecordForm {...shared} start={month} kind={kind} code="IM-0042" readAgain={readAgain} save={save} />, permissions);
const area = { isOfArea: () => false, drop: () => {} };
function Watch() {
  useAccessWatch(area);
  return null;
}
const loseAccess = (client: QueryClient) =>
  void client.setQueryData<{ workspace: object }>(
    currentUserKey,
    (user) => user && { ...user, workspace: { ...user.workspace, permissions: [] } },
  );
const turnOnReviews = (client: QueryClient) =>
  act(() => void client.setQueryData<object>(currentUserKey, (user) => user && { ...user, rental_fees_enabled: true }));
const press = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const amount = () => screen.getByLabelText("Valor");
// The first field of its sheet has the focus from the start: a click in it only moves the caret.
const typeRent = async (text: string) => {
  const rent = screen.getByLabelText("Aluguel deste mês");
  await userEvent.clear(rent);
  await userEvent.type(rent, text);
};
const refused = (field: string, message: string) =>
  new ApiError(new Response(null, { status: 422 }), { error: { code: "validation_error", field, message } });

const conflict = () =>
  new ApiError(new Response(null, { status: 409 }), { error: { code: "conflict", field: null, message: "Mudou." } });
const changed = "Este mês mudou. Confira o que falta antes de salvar.";
const holder = (text: string) => screen.getByText(text).closest("[tabindex]");

describe("recording", () => {
  it.each([
    ["late", { situation: "late" as const, late: 97_143 }, "971,43", /Faltam R\$ 971,43/],
    ["covered", {}, "", /Pelo contrato, este mês seria R\$ 1\.071,43\. Aqui está R\$ 2\.500,00\./],
  ])("never proposes more than the contract asks in a month to check: %s", (_, changes, proposed, text) => {
    const byContract = { rent: 107_143, condominium: null, propertyTax: null, fee: 10_714, total: 107_143 };
    record("receipt", january({ isToCheck: true, missing: 142_857, byContract, ...changes }));
    expect(amount()).toHaveValue(proposed);
    expect(amount()).toHaveAccessibleDescription(text);
  });

  it("proposes what is missing, today, and tells it with the amount", async () => {
    record("receipt", january({ missing: 100_000 }));
    expect(screen.getByLabelText("Dia do recebimento")).toHaveValue("2027-02-22");
    expect(amount()).toHaveValue("1.000,00");
    expect(amount()).toHaveAccessibleDescription(/O sistema não movimenta dinheiro\. Faltam R\$ 1\.000,00/);
    await userEvent.click(amount());
    await userEvent.keyboard("400");
    await press("Salvar recebimento");
    expect(await screen.findByText("Recebimento registrado.")).toBeInTheDocument();
    expect(save).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ kind: "receipt", on: "2027-02-22", amount: 40_000, lateCharges: 0 }),
      expect.any(String),
      expect.objectContaining({ missing: 100_000 }),
    );
    expect(onSaved).toHaveBeenCalledOnce();
  });

  it("takes only a penalty in a month that is paid", async () => {
    record("receipt", paid());
    expect(screen.getByText("O aluguel deste mês está pago. Registre só a multa e os juros.")).toBeInTheDocument();
    expect(screen.queryByLabelText("Valor")).not.toBeInTheDocument();
    await press("Salvar recebimento");
    expect(await screen.findByText("Informe a multa e os juros.")).toBeInTheDocument();
    expect(save).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Multa e juros")).toHaveAccessibleDescription(/O aluguel deste mês está pago\./);
    await userEvent.type(screen.getByLabelText("Multa e juros"), "260");
    await press("Salvar recebimento");
    await waitFor(() => expect(save.mock.lastCall?.[0]).toMatchObject({ amount: 0, lateCharges: 26_000 }));
  });

  it("asks to confirm what was advanced only when the API asks, and again when the amount changes", async () => {
    save.mockRejectedValueOnce(refused("confirmsAdvance", "Confirme que você adiantou o resto."));
    record("transfer", january());
    expect(screen.getByRole("radio", { name: /^Bia Inventada/ })).toBeChecked();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    await userEvent.type(amount(), "2.250");
    await press("Salvar repasse");
    const tick = await screen.findByRole("checkbox", { name: "Confirmo que adiantei o resto" });
    await waitFor(() => expect(tick).toHaveFocus());
    expect(tick).toHaveAccessibleDescription(/O inquilino ainda não pagou este mês\./);
    await userEvent.click(tick);
    await userEvent.type(amount(), "0");
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it.each([
    { has: { condominium: 48_000, propertyTax: 12_000 }, bills: "condomínio e IPTU" },
    { has: { condominium: 48_000, propertyTax: null }, bills: "condomínio" },
    { has: { condominium: null, propertyTax: 12_000 }, bills: "IPTU" },
  ])("says before the transfer that the month has $bills", ({ has, bills }) => {
    record("transfer", paid({ amounts: { ...paid().amounts, ...has } }));
    expect(amount()).toHaveAccessibleDescription(
      new RegExp(`Este mês inclui ${bills}\\. Se foi você quem pagou, registre o desconto antes do repasse\\.$`),
    );
  });

  it.each([
    { why: "the month has no bill", kind: "transfer" as const, month: paid() },
    { why: "there is a deduction", kind: "transfer" as const, month: paid({ amounts: { ...paid().amounts, condominium: 48_000 }, deducted: 48_000 }) },
    { why: "it is the deduction", kind: "deduction" as const, month: paid({ amounts: { ...paid().amounts, condominium: 48_000 } }) },
  ])("says nothing of the bills when $why", ({ kind, month }) => {
    record(kind, month);
    expect(screen.queryByText(/^Este mês inclui/)).not.toBeInTheDocument();
  });

  it("asks for whom when there are several landlords", async () => {
    const landlords = [
      { id: "bia", name: "Bia Inventada", transferred: 100_000, isLandlord: true },
      { id: "caio", name: "Caio Exemplo", transferred: 0, isLandlord: true },
    ];
    record("transfer", paid({ landlords }));
    expect(screen.getByRole("radio", { name: /^Bia Inventada/ })).toHaveAccessibleDescription(
      "Já recebeu R$ 1.000,00 neste mês",
    );
    await press("Salvar repasse");
    expect(await screen.findByText("Escolha para quem.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Caio Exemplo" }));
    await press("Salvar repasse");
    await waitFor(() => expect(save.mock.lastCall?.[0]).toMatchObject({ landlord: "caio", amount: 225_000 }));
  });

  const withShares = [
    { id: "bia", name: "Bia Inventada", transferred: 0, proposed: 135_000, isLandlord: true },
    { id: "caio", name: "Caio Exemplo", transferred: 10_000, proposed: 80_000, isLandlord: true },
  ];

  it("proposes what the API says for the chosen landlord, until the person types an amount", async () => {
    record("transfer", paid({ landlords: withShares, toTransfer: 215_000 }));
    expect(screen.getByText("Sugerido pela porcentagem de cada um. Você pode mudar o valor.")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /^Caio Exemplo/ })).toHaveAccessibleDescription(
      "Repasse sugerido: R$ 800,00 · Já recebeu R$ 100,00 neste mês",
    );
    expect(amount()).toHaveValue("");
    await userEvent.click(screen.getByRole("radio", { name: /^Bia Inventada/ }));
    expect(amount()).toHaveValue("1.350,00");
    await userEvent.click(screen.getByRole("radio", { name: /^Caio Exemplo/ }));
    expect(amount()).toHaveValue("800,00");
    await userEvent.clear(amount());
    await userEvent.type(amount(), "500");
    await userEvent.click(screen.getByRole("radio", { name: /^Bia Inventada/ }));
    await press("Salvar repasse");
    await waitFor(() => expect(save.mock.lastCall?.[0]).toMatchObject({ landlord: "bia", amount: 50_000 }));
  });

  it("proposes the whole, and says why, when the percentages changed after a transfer", () => {
    const landlords = withShares.map((landlord) => ({ ...landlord, proposed: undefined }));
    record("transfer", paid({ landlords, toTransfer: 215_000, haveSharesChanged: true }));
    expect(
      screen.getByText("As porcentagens mudaram depois de um repasse deste mês. Confira o valor de cada um."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Repasse sugerido/)).not.toBeInTheDocument();
    expect(amount()).toHaveValue("2.150,00");
  });

  it("offers nothing to who left the rental, and chooses the only landlord that stayed", async () => {
    const landlords = [
      { id: "bia", name: "Bia Inventada", transferred: 100_000, isLandlord: false },
      { id: "caio", name: "Caio Exemplo", transferred: 0, isLandlord: true },
    ];
    record("transfer", paid({ landlords }));
    expect(screen.getByRole("radio")).toBeChecked();
    expect(screen.getByRole("radio")).toHaveAccessibleName("Caio Exemplo");
  });

  it("leaves only the way out once somebody of the rental was anonymized", async () => {
    const message = "Os dados de uma pessoa desta locação foram apagados.";
    const detail = { code: "refused", field: null, message, reason: "person_erased" };
    save.mockRejectedValueOnce(new ApiError(new Response(null, { status: 409 }), { error: detail }));
    record("receipt", january());
    await press("Salvar recebimento");
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar recebimento" })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button").some(({ textContent }) => textContent === "Fechar")).toBe(true);
  });

  it("fills what fits of the brokerage, and keeps what the person typed", async () => {
    record("deduction", paid({ brokerage: { missing: 250_000, fits: 225_000 } }));
    const reason = screen.getByLabelText("Motivo do desconto");
    expect(amount()).toHaveValue("");
    await userEvent.selectOptions(reason, "Comissão da locação");
    expect(amount()).toHaveValue("2.250,00");
    expect(
      screen.getByText("Faltam R$ 2.500,00 da comissão. Neste mês cabem R$ 2.250,00."),
    ).toBeInTheDocument();
    await userEvent.selectOptions(reason, "Conserto");
    expect(amount()).toHaveValue("");
    await userEvent.type(amount(), "80");
    await userEvent.selectOptions(reason, "Comissão da locação");
    expect(amount()).toHaveValue("80,00");
  });

  it("says where the same money may already be, one text at a time", async () => {
    const statement = "No Financeiro, lance este valor só se ele não veio pelo extrato.";
    const deal = "Se você fechou esta locação em Negócios, a comissão já está em Comissões: não lance de novo no Financeiro.";
    const { unmount } = record("fee", paid({ way: "direct", feeToReceive: 25_000, brokerage: { missing: 250_000, fits: 0 } }));
    expect(amount()).toHaveAccessibleDescription(expect.stringContaining(statement));
    expect(screen.queryByText(deal)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Comissão da locação" }));
    expect(amount()).toHaveAccessibleDescription(expect.stringContaining(deal));
    expect(screen.queryByText(statement)).not.toBeInTheDocument();
    unmount();

    record("deduction", paid({ brokerage: { missing: 250_000, fits: 225_000 } }));
    const reason = screen.getByLabelText("Motivo do desconto");
    await userEvent.selectOptions(reason, "Conserto");
    expect(screen.queryByText(/Financeiro|Comissões/)).not.toBeInTheDocument();
    await userEvent.selectOptions(reason, "Comissão da locação");
    expect(amount()).toHaveAccessibleDescription(expect.stringContaining(deal));
  });

  it("says that the fee waits in Financeiro, only with the reviews on", async () => {
    const review = "Vai para Financeiro, em Taxas de aluguel, para você confirmar.";
    const deal =
      "Vai para Financeiro, em Taxas de aluguel. Se você fechou esta locação em Negócios, a comissão já está em Comissões: confirme só uma das duas.";
    const month = paid({ way: "direct", feeToReceive: 25_000, brokerage: { missing: 250_000, fits: 0 } });
    const { client } = record("fee", month, ["finance:access"]);
    expect(screen.queryByText(review)).not.toBeInTheDocument();
    turnOnReviews(client);
    expect(await screen.findByText(review)).toBeInTheDocument();
    expect(amount()).toHaveAccessibleDescription(expect.stringContaining(review));
    await userEvent.click(screen.getByRole("radio", { name: "Comissão da locação" }));
    expect(amount()).toHaveAccessibleDescription(expect.stringContaining(deal));
    await userEvent.click(screen.getByRole("radio", { name: "Administração" }));
    await press("Salvar taxa");
    expect((await screen.findByText("Taxa registrada.")).closest("[data-sonner-toast]")).not.toHaveTextContent("Financeiro");
  });

  describe("the fee that nothing takes to Financeiro", () => {
    const finances = ["finance:access"];
    const direct = paid({ way: "direct", feeToReceive: 25_000, brokerage: { missing: 250_000, fits: 0 } });
    const ofFee = "Ela não vai sozinha para o Financeiro. Se não veio pelo extrato, lance lá.";
    const ofTransfer = "A taxa do mês, R$ 250,00, ficou com você e não vai sozinha para o Financeiro. Se ainda não lançou, lance lá à mão.";

    it.each([
      { kind: "fee" as const, month: direct, submit: "Salvar taxa", notice: "Taxa registrada.", text: ofFee },
      { kind: "transfer" as const, month: paid(), submit: "Salvar repasse", notice: "Repasse registrado.", text: ofTransfer },
    ])("is said after the $kind, until the notice is closed", async ({ kind, month, submit, notice, text }) => {
      record(kind, month, finances);
      await press(submit);
      expect((await screen.findByText(notice)).closest("[data-sonner-toast]")).toHaveTextContent(text);
      // The sheet of this test never closes, and jsdom has no style that gives the pointer back to the notice.
      fireEvent.click(within(screen.getByText(text).closest("li")!).getByRole("button", { name: "Fechar" }));
      await waitFor(() => expect(screen.queryByText(text)).not.toBeInTheDocument());
    });

    it.each([
      { why: "the person has no Financeiro", month: paid(), permissions: [] },
      { why: "there is more to transfer", month: paid(), permissions: finances, typed: "1.000" },
      { why: "the tenant still owes a part", month: january({ received: 150_000, missing: 100_000, earnedFee: 15_000, toTransfer: 135_000 }), permissions: finances },
      { why: "the amount of the month is still to be chosen", month: paid({ isToCheck: true }), permissions: finances },
      { why: "there is no fee", month: paid({ earnedFee: 0, toTransfer: 250_000 }), permissions: finances },
    ])("is not said after a transfer when $why", async ({ month, permissions, typed }) => {
      record("transfer", month, permissions);
      if (typed) {
        await userEvent.click(amount());
        await userEvent.keyboard(typed);
      }
      await press("Salvar repasse");
      expect(await screen.findByText("Repasse registrado.")).toBeInTheDocument();
      expect(screen.queryByText(/Financeiro/)).not.toBeInTheDocument();
    });

    it("leaves with the access, and is not said when it was lost while the month was sent", async () => {
      const { client, unmount } = record("transfer", paid(), finances);
      render(<Watch />, { wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider> });
      await press("Salvar repasse");
      expect(await screen.findByText(ofTransfer)).toBeInTheDocument();
      act(() => loseAccess(client));
      await waitFor(() => expect(screen.queryByText(ofTransfer)).not.toBeInTheDocument());
      unmount();

      const again = record("transfer", paid(), finances);
      save.mockImplementationOnce(async () => loseAccess(again.client));
      await press("Salvar repasse");
      expect(await screen.findByText("Repasse registrado.")).toBeInTheDocument();
      expect(screen.queryByText(ofTransfer)).not.toBeInTheDocument();
    });

    it("is not said of the brokerage, which may already be in Comissões", async () => {
      record("fee", direct, finances);
      await userEvent.click(screen.getByRole("radio", { name: "Comissão da locação" }));
      await press("Salvar taxa");
      expect(await screen.findByText("Taxa registrada.")).toBeInTheDocument();
      expect(screen.queryByText(/não vai sozinha/)).not.toBeInTheDocument();
    });
  });

  it("starts with the brokerage when it is all that is missing", () => {
    record("fee", paid({ way: "direct", feeToReceive: 0, brokerage: { missing: 250_000, fits: 0 } }));
    expect(screen.getByRole("radio", { name: "Comissão da locação" })).toBeChecked();
    expect(amount()).toHaveValue("2.500,00");
  });

  it("shows the month as it is now when somebody recorded before, and keeps what was typed", async () => {
    save.mockRejectedValueOnce(conflict());
    const now = january({ missing: 100_000, received: 150_000 });
    readAgain.mockResolvedValueOnce(now);
    record("receipt", january());
    await userEvent.click(amount());
    await userEvent.keyboard("400");
    await press("Salvar recebimento");
    await waitFor(() => expect(holder(changed)).toHaveFocus());
    expect(screen.getByText("Faltam R$ 1.000,00")).toBeInTheDocument();
    expect(amount()).toHaveValue("400,00");
    await press("Salvar recebimento");
    await waitFor(() => expect(save.mock.lastCall?.[2]).toBe(now));
    expect(save.mock.lastCall?.[0]).toMatchObject({ amount: 40_000 });
  });

  it("leaves to the page what to say when it goes away while the month is read again", async () => {
    save.mockRejectedValueOnce(conflict());
    let fail = () => {};
    readAgain.mockReturnValueOnce(new Promise((_, reject) => (fail = () => reject(new TypeError("network")))));
    const queryKey = ["properties", "record", "imovel"];
    function Page() {
      const { data } = useQuery({ queryKey, queryFn: () => "seen", staleTime: Infinity });
      const isShown = data !== "lost";
      useErasedRecord(queryKey, isShown, isShown ? undefined : "gone");
      if (!isShown) return <h1>Imóvel</h1>;
      return (
        <SheetPage value="imovel">
          <FormSheet title="Mês" open onOpenChange={() => {}}>
            <MonthRecordForm {...shared} start={january()} kind="receipt" code="IM-0042" readAgain={readAgain} save={save} />
          </FormSheet>
        </SheetPage>
      );
    }
    const { client } = renderSignedIn(<><Page /><Toaster /></>);
    await userEvent.click(amount());
    await userEvent.keyboard("400");
    await press("Salvar recebimento");
    await waitFor(() => expect(readAgain).toHaveBeenCalledOnce());
    act(() => void client.setQueryData(queryKey, "lost"));
    expect(await screen.findByText("O que você digitou não foi salvo.")).toBeInTheDocument();
    fail();
    await act(() => new Promise((resolve) => setTimeout(resolve, 100)));
    expect(document.querySelectorAll("[data-sonner-toast]")).toHaveLength(1);
  });

  it("proposes the new amount when the person typed none", async () => {
    save.mockRejectedValueOnce(conflict());
    readAgain.mockResolvedValueOnce(january({ missing: 100_000, received: 150_000 }));
    record("receipt", january());
    await press("Salvar recebimento");
    expect(await screen.findByText(changed)).toBeInTheDocument();
    expect(amount()).toHaveValue("1.000,00");
  });

  it("offers to read again when the answer was lost, and repeats the same record", async () => {
    save.mockRejectedValueOnce(new TypeError("network"));
    readAgain.mockRejectedValueOnce(new TypeError("network")).mockResolvedValueOnce(january());
    record("receipt", january());
    await press("Salvar recebimento");
    const lost = "Não deu para confirmar se foi salvo. Confira os registros do mês antes de repetir.";
    expect(await screen.findByText(lost)).toBeInTheDocument();
    expect(holder(lost)).toHaveFocus();
    await press("Conferir");
    expect(await screen.findByText("Não foi possível conferir. Tente de novo.")).toBeInTheDocument();
    await press("Conferir");
    const updated = "O mês foi atualizado. Confira antes de salvar de novo.";
    expect(await screen.findByText(updated)).toBeInTheDocument();
    expect(holder(updated)).toHaveFocus();
    await press("Salvar recebimento");
    await waitFor(() => expect(save).toHaveBeenCalledTimes(2));
    expect(save.mock.calls[1]?.[1]).toBe(save.mock.calls[0]?.[1]);
  });

  it("does not offer a brokerage that is not missing", () => {
    record("fee", paid({ way: "direct", feeToReceive: 25_000, brokerage: { missing: 0, fits: 0 } }));
    expect(amount()).toHaveValue("250,00");
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  });
});

it("asks to confirm a month below what was paid", async () => {
  save.mockRejectedValueOnce(refused("confirmsLower", "R$ 100,00 vão ficar como pago a mais."));
  show(<MonthAmountsForm {...shared} start={paid()} readAgain={readAgain} save={save} />);
  expect(screen.queryByLabelText("Condomínio")).not.toBeInTheDocument();
  expect(screen.getByLabelText("Taxa de administração")).toHaveAccessibleDescription(
    "Não muda sozinha quando você muda o aluguel.",
  );
  await typeRent("2400");
  await press("Salvar valores");
  const tick = await screen.findByRole("checkbox", { name: "Confirmo o novo valor" });
  expect(screen.getByText("R$ 100,00 vão ficar como pago a mais.")).toBeInTheDocument();
  await userEvent.click(tick);
  await press("Salvar valores");
  await waitFor(() =>
    expect(save).toHaveBeenLastCalledWith(
      { rent: 240_000, condominium: null, propertyTax: null, fee: 25_000 },
      true,
      expect.any(String),
      expect.objectContaining({ month: "2027-01" }),
    ),
  );
});

it("says the fee that the contract gives over the amounts of now", () => {
  show(<MonthAmountsForm {...shared} start={paid({ contractFee: 24_000 })} readAgain={readAgain} save={save} />);
  expect(screen.getByLabelText("Taxa de administração")).toHaveAccessibleDescription(
    "Não muda sozinha quando você muda o aluguel. Pelo contrato, com os valores que o mês tem agora, seria R$ 240,00.",
  );
});

it("does not undo the fee that somebody else changed", async () => {
  save.mockRejectedValueOnce(conflict());
  readAgain.mockResolvedValueOnce(paid({ amounts: { ...paid().amounts, fee: 20_000 } }));
  show(<MonthAmountsForm {...shared} start={paid()} readAgain={readAgain} save={save} />);
  await typeRent("2600");
  await press("Salvar valores");
  expect(await screen.findByText(changed)).toBeInTheDocument();
  expect(screen.getByLabelText("Aluguel deste mês")).toHaveValue("2.600,00");
  expect(screen.getByLabelText("Taxa de administração")).toHaveValue("200,00");
});

describe("turning the control on", () => {
  const start: ControlStart = {
    isOn: false,
    way: "account",
    startsIn: "2025-06",
    endsIn: "2028-02",
    firstMonth: "2027-02",
    charges: null,
    condominium: null,
    propertyTax: null,
    hasCondominium: true,
    hasPropertyTax: false,
    isChargeFixed: false,
    monthsToChangeFrom: [],
    payersFrom: null,
  };
  const ofRental = { ...shared, propertyId: "imovel", recordId: "locacao", about: { rental_version: 3 } };

  it("asks what the contract does not say", async () => {
    show(<RentalControlForm {...ofRental} start={start} save={save} />);
    await press("Começar controle");
    expect(await screen.findByText("Escolha de qual mês é o aluguel.")).toBeInTheDocument();
    expect(screen.queryByText("Quem paga o IPTU?")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: /^De fevereiro/ }));
    expect(screen.getAllByRole("status")[0]).toHaveTextContent("A lei só permite cobrar adiantado em alguns casos.");
    await userEvent.click(screen.getByRole("radio", { name: /^Vem com o aluguel/ }));
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Mês" }), "janeiro");
    await press("Começar controle");
    await waitFor(() =>
      expect(save).toHaveBeenCalledExactlyOnceWith({
        firstMonth: "2027-01",
        charges: "current",
        condominium: "withRent",
        propertyTax: null,
        payersFrom: null,
      }),
    );
  });

  it.each([
    {
      way: "account" as const,
      text: "O aluguel de um imóvel de outra pessoa, quando passa pela sua conta, não é receita sua. No Financeiro, lance só a sua taxa e, se houver, a comissão da locação.",
    },
    {
      way: "direct" as const,
      text: "O controle não lança nada no Financeiro. Quando receber a sua taxa ou a comissão da locação, lance lá só se ela não veio pelo extrato.",
    },
  ])("says what goes to Financeiro ($way)", async ({ way, text }) => {
    const { client } = show(<RentalControlForm {...ofRental} start={{ ...start, way }} save={save} />);
    expect(screen.getByText(text)).toBeInTheDocument();
    turnOnReviews(client);
    expect(await screen.findByText(/em Taxas de aluguel, e só (entram|entra) no livro quando você confirmar\.$/)).toBeInTheDocument();
    expect(screen.queryByText(text)).not.toBeInTheDocument();
  });

  it.each([
    ["De janeiro", "previous"],
    ["De fevereiro", "current"],
  ])("saves the rent due in February as the one %s", async (name, charges) => {
    show(<RentalControlForm {...ofRental} start={{ ...start, hasCondominium: false }} save={save} />);
    const month = screen.getByRole("radiogroup", { name: "O aluguel que vence em fevereiro é de qual mês?" });
    await userEvent.click(within(month).getByRole("radio", { name: new RegExp(`^${name}`) }));
    await press("Começar controle");
    await waitFor(() => expect(save).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ charges })));
  });

  it("says why the month that is charged does not change now", () => {
    show(
      <RentalControlForm
        {...ofRental}
        start={{ ...start, isOn: true, charges: "previous", condominium: "tenant", isChargeFixed: true }}
        save={save}
      />,
    );
    expect(
      screen.getByText("O aluguel que vence em fevereiro é o de janeiro. Para mudar, remova antes os registros dos meses."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: /^De fevereiro/ })).not.toBeInTheDocument();
  });
});
