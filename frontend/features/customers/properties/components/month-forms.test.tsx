import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { FormSheet } from "@/components/shared/form-sheet";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { ApiError } from "@/lib/api/client";
import type { ControlStart, MonthDetail, RecordKind } from "../schemas/month";
import { MonthAmountsForm, MonthRecordForm, RentalControlForm } from "./month-forms";
import { january, paid } from "./month-test-support";

let save: ReturnType<typeof vi.fn<(...sent: unknown[]) => Promise<unknown>>>;
const onSaved = vi.fn();
const shared = { onSaved, onReload: async () => {} };

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2027-02-22T15:00:00Z"), toFake: ["Date"] });
  save = vi.fn(async () => {});
  onSaved.mockReset();
});
afterEach(() => {
  vi.useRealTimers();
});

const show = (form: React.ReactNode) =>
  renderSignedIn(
    <>
      <FormSheet title="Mês" open onOpenChange={() => {}}>
        {form}
      </FormSheet>
      <Toaster />
    </>,
  );
const record = (kind: RecordKind, month: MonthDetail) =>
  show(<MonthRecordForm {...shared} start={month} kind={kind} code="IM-0042" save={save} />);
const press = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const amount = () => screen.getByLabelText("Valor");
const refused = (field: string, message: string) =>
  new ApiError(new Response(null, { status: 422 }), { error: { code: "validation_error", field, message } });

describe("recording", () => {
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
    await userEvent.type(screen.getByLabelText("Multa e juros"), "260");
    await press("Salvar recebimento");
    await waitFor(() => expect(save).toHaveBeenCalledWith(expect.objectContaining({ amount: 0, lateCharges: 26_000 })));
  });

  it("asks to confirm what was advanced only when the API asks, and again when the amount changes", async () => {
    save.mockRejectedValueOnce(refused("confirmsAdvance", "Confirme que você adiantou o resto."));
    record("transfer", january());
    expect(screen.getByRole("radio", { name: "Bia Inventada" })).toBeChecked();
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

  it("asks for whom when there are several landlords", async () => {
    const landlords = [
      { id: "bia", name: "Bia Inventada", transferred: 100_000 },
      { id: "caio", name: "Caio Exemplo", transferred: 0 },
    ];
    record("transfer", paid({ landlords }));
    expect(screen.getByRole("radio", { name: "Bia Inventada" })).toHaveAccessibleDescription(
      "Já recebeu R$ 1.000,00 neste mês",
    );
    await press("Salvar repasse");
    expect(await screen.findByText("Escolha para quem.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Caio Exemplo" }));
    await press("Salvar repasse");
    await waitFor(() =>
      expect(save).toHaveBeenCalledWith(expect.objectContaining({ landlord: "caio", amount: 225_000 })),
    );
  });

  it("fills what fits of the brokerage, and keeps what the person typed", async () => {
    record("deduction", paid({ brokerage: { missing: 250_000, fits: 225_000 } }));
    const reason = screen.getByLabelText("Motivo do desconto");
    expect(amount()).toHaveValue("");
    await userEvent.selectOptions(reason, "Corretagem da locação");
    expect(amount()).toHaveValue("2.250,00");
    expect(
      screen.getByText("Faltam R$ 2.500,00 da comissão. Neste mês cabem R$ 2.250,00."),
    ).toBeInTheDocument();
    await userEvent.selectOptions(reason, "Conserto");
    expect(amount()).toHaveValue("");
    await userEvent.type(amount(), "80");
    await userEvent.selectOptions(reason, "Corretagem da locação");
    expect(amount()).toHaveValue("80,00");
  });

  it("does not offer a brokerage that is not missing", () => {
    record("fee", paid({ way: "direct", feeToReceive: 25_000, brokerage: { missing: 0, fits: 0 } }));
    expect(amount()).toHaveValue("250,00");
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  });
});

it("asks to confirm a month below what was paid", async () => {
  save.mockRejectedValueOnce(refused("confirmsLower", "R$ 100,00 vão ficar como pago a mais."));
  show(<MonthAmountsForm {...shared} start={paid()} save={save} />);
  expect(screen.queryByLabelText("Condomínio")).not.toBeInTheDocument();
  await userEvent.click(screen.getByLabelText("Aluguel deste mês"));
  await userEvent.keyboard("2400");
  await press("Salvar valores");
  const tick = await screen.findByRole("checkbox", { name: "Confirmo o novo valor" });
  expect(screen.getByText("R$ 100,00 vão ficar como pago a mais.")).toBeInTheDocument();
  await userEvent.click(tick);
  await press("Salvar valores");
  await waitFor(() =>
    expect(save).toHaveBeenLastCalledWith({ rent: 240_000, condominium: null, propertyTax: null, fee: 25_000 }, true),
  );
});

describe("turning the control on", () => {
  const start: ControlStart = {
    isOn: false,
    way: "account",
    startsIn: "2025-06",
    firstMonth: "2027-02",
    charges: null,
    condominium: null,
    propertyTax: null,
    hasCondominium: true,
    hasPropertyTax: false,
    isChargeFixed: false,
  };

  it("asks what the contract does not say", async () => {
    show(<RentalControlForm {...shared} start={start} save={save} />);
    await press("Começar controle");
    expect(await screen.findByText("Escolha qual mês o vencimento cobra.")).toBeInTheDocument();
    expect(screen.queryByText("Quem paga o IPTU?")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "O próprio mês" }));
    expect(screen.getByRole("status")).toHaveTextContent("A lei só permite cobrar adiantado em alguns casos.");
    await userEvent.click(screen.getByRole("radio", { name: "Vem com o aluguel" }));
    await userEvent.selectOptions(screen.getByLabelText("Mês"), "janeiro");
    await press("Começar controle");
    await waitFor(() =>
      expect(save).toHaveBeenCalledExactlyOnceWith({
        firstMonth: "2027-01",
        charges: "current",
        condominium: "withRent",
        propertyTax: null,
      }),
    );
  });

  it("says why the month that is charged does not change now", () => {
    show(
      <RentalControlForm
        {...shared}
        start={{ ...start, isOn: true, charges: "previous", condominium: "tenant", isChargeFixed: true }}
        save={save}
      />,
    );
    expect(
      screen.getByText("O vencimento cobra o mês que terminou. Para mudar, remova antes os registros dos meses."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "O próprio mês" })).not.toBeInTheDocument();
  });
});
