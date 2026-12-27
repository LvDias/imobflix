"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useId, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { OptionSelect } from "@/components/shared/option-select";
import { RadioField } from "@/components/shared/radio-field";
import { useActionId } from "@/components/shared/use-action-id";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { ApiError } from "@/lib/api/client";
import { currentUserKey, useCurrentUser } from "@/lib/session";
import type { MonthControl } from "../api/month-answers";
import { useMonthMoves } from "../api/use-rental-months";
import type { ControlChoices, ControlStart, MonthAmounts, MonthDetail, RecordKind } from "../schemas/month";
import {
  amountsSchema,
  controlSchema,
  hasOtherPayers,
  recordSchema,
  takesOnlyLateCharges,
  toAmounts,
  toControl,
  toRecord,
  type AmountValues,
  type ControlValues,
  type NewRecord,
  type RecordValues,
} from "../schemas/month-forms";
import { ConfirmTick } from "./confirm-tick";
import { FromMonth, MonthMoves, sawMoves } from "./month-moves";
import { contractTexts, currentMonth, monthText, owed, payerOptions, payerQuestions, reais, reasonTexts } from "./month-texts";
import { PropertyForm, type PropertyFormProps } from "./property-form";

const unconfirmed = "Não deu para confirmar se foi salvo. Confira os registros do mês antes de repetir.";
const before = async () => true;
const selectAll = (event: React.FocusEvent<HTMLInputElement>) => event.currentTarget.select();
const proposal = (cents: number) => (cents > 0 ? formatMoney(cents) : "");

// Of the month, in place of a failure. With `read`, offers to read it again.
function MonthNotice({ text, read }: { text: string; read?: () => Promise<unknown> }) {
  const { isError, isPending, isSuccess, mutate } = useMutation({ networkMode: "always", mutationFn: async () => read?.() });
  return (
    <div key={String(isSuccess)} ref={focusOnMount} tabIndex={-1}>
      <FormAlert>
        <p>{isSuccess ? "O mês foi atualizado. Confira antes de salvar de novo." : text}</p>
        {read && !isSuccess && (
          <Button
            variant="outline"
            type="button"
            className="mt-2 h-11 text-foreground aria-disabled:opacity-50 md:h-9"
            aria-disabled={isPending}
            onClick={() => {
              if (!isPending) mutate();
            }}
          >
            {isPending ? "Conferindo…" : "Conferir"}
          </Button>
        )}
        <p role="status" className="empty:sr-only">
          {isError && "Não foi possível conferir. Tente de novo."}
        </p>
      </FormAlert>
    </div>
  );
}

type MonthFormProps = PropertyFormProps<MonthDetail> & {
  readAgain: () => Promise<MonthDetail>;
  // From the names of the API to the ones of the form.
  fieldNames?: Record<string, string>;
  // As in `useLateFailure`, for what changes the month. What registers in it has none.
  recordId?: string;
};

// The month on the screen. When it changed elsewhere, or the answer was lost, only it is read again: what was typed stays.
function useMonth(start: MonthDetail, readAgain: MonthFormProps["readAgain"], lostText: string, follow: (now: MonthDetail) => void) {
  const [month, setMonth] = useState(start);
  async function read() {
    const now = await readAgain();
    follow(now);
    setMonth(now);
  }
  async function explain(error: Error) {
    if (error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused") {
      const wasRead = await read().then(
        () => true,
        () => false,
      );
      const text = "Este mês mudou. Confira o que falta antes de salvar.";
      return <MonthNotice text={text} read={wasRead ? undefined : read} />;
    }
    return isUnconfirmed(error) && <MonthNotice text={lostText} read={read} />;
  }
  return { month, explain };
}

type RecordTexts = { title: string; day: string; submit: string; notice: string };

export function recordTexts(kind: RecordKind, way: MonthDetail["way"]): RecordTexts {
  const texts: Record<RecordKind, RecordTexts> = {
    receipt:
      way === "direct"
        ? {
            title: "Registrar pagamento ao proprietário",
            day: "Dia do pagamento",
            submit: "Salvar pagamento",
            notice: "Pagamento registrado.",
          }
        : {
            title: "Registrar recebimento",
            day: "Dia do recebimento",
            submit: "Salvar recebimento",
            notice: "Recebimento registrado.",
          },
    transfer: { title: "Registrar repasse", day: "Dia do repasse", submit: "Salvar repasse", notice: "Repasse registrado." },
    deduction: {
      title: "Registrar desconto do repasse",
      day: "Dia do desconto",
      submit: "Salvar desconto",
      notice: "Desconto registrado.",
    },
    return: {
      title: "Registrar devolução ao inquilino",
      day: "Dia da devolução",
      submit: "Salvar devolução",
      notice: "Devolução registrada.",
    },
    fee: { title: "Registrar taxa recebida", day: "Dia do recebimento", submit: "Salvar taxa", notice: "Taxa registrada." },
  };
  return texts[kind];
}

const deductions = (["condominium", "propertyTax", "repair", "brokerage", "other"] as const).map((value) => ({
  value,
  label: reasonTexts[value],
}));
const feeKinds = (["administration", "brokerage"] as const).map((value) => ({ value, label: reasonTexts[value] }));

const isBrokerage = (kind: RecordKind, { feeKind, reason }: Pick<RecordValues, "feeKind" | "reason">) =>
  kind === "deduction" ? reason === "brokerage" : kind === "fee" && feeKind === "brokerage";

function missingText(kind: RecordKind, month: MonthDetail, values: Pick<RecordValues, "feeKind" | "reason">) {
  const { brokerage, feeToReceive, missing, paidInExcess, toTransfer } = month;
  if (isBrokerage(kind, values) && brokerage) {
    const fits = kind === "deduction" ? `. Neste mês cabem ${reais(brokerage.fits)}.` : "";
    return `Faltam ${reais(brokerage.missing)} da comissão${fits}`;
  }
  switch (kind) {
    case "receipt":
      if (owed(month) > 0) return `Faltam ${reais(owed(month))}`;
      if (missing > 0) return contractTexts(month)[0] ?? `Valor do mês: ${reais(month.total)}`;
      return "O aluguel deste mês está pago. Registre só a multa e os juros.";
    case "return":
      return `Pago a mais: ${reais(paidInExcess)}`;
    case "fee":
      return `Taxa a receber: ${reais(feeToReceive)}`;
    default:
      return `A repassar: ${reais(toTransfer)}`;
  }
}

const hasProposals = ({ landlords }: MonthDetail) => landlords.some(({ proposed }) => proposed !== undefined);

function proposedAmount(kind: RecordKind, month: MonthDetail, values: Pick<RecordValues, "feeKind" | "landlord" | "reason">) {
  const { brokerage, feeToReceive, paidInExcess, toTransfer } = month;
  if (isBrokerage(kind, values)) return proposal((kind === "deduction" ? brokerage?.fits : brokerage?.missing) ?? 0);
  const amounts: Record<RecordKind, number> = {
    receipt: owed(month),
    transfer: hasProposals(month) ? (month.landlords.find(({ id }) => id === values.landlord)?.proposed ?? 0) : toTransfer,
    deduction: 0,
    return: paidInExcess,
    fee: feeToReceive,
  };
  return proposal(amounts[kind]);
}

// Who pays the bill takes it off what goes to the owner, or passes on money that was already spent.
function billsText({ actions, amounts, deducted }: MonthDetail) {
  if (deducted > 0 || !actions.includes("deduction")) return undefined;
  const bills = [amounts.condominium && "condomínio", amounts.propertyTax && "IPTU"].filter(Boolean);
  if (bills.length === 0) return undefined;
  return `Este mês inclui ${bills.join(" e ")}. Se foi você quem pagou, registre o desconto antes do repasse.`;
}

// The same money may already be in Financeiro. One text at a time.
function countedText(kind: RecordKind, values: Pick<RecordValues, "feeKind" | "reason">, goesToReview: boolean) {
  if (isBrokerage(kind, values)) {
    if (goesToReview) {
      return "Vai para Financeiro, em Taxas de aluguel. Se você fechou esta locação em Negócios, a comissão já está em Comissões: confirme só uma das duas.";
    }
    return "Se você fechou esta locação em Negócios, a comissão já está em Comissões: não lance de novo no Financeiro.";
  }
  if (kind === "fee" && goesToReview) return "Vai para Financeiro, em Taxas de aluguel, para você confirmar.";
  return kind === "fee" ? "No Financeiro, lance este valor só se ele não veio pelo extrato." : undefined;
}

const missesBrokerage = ({ brokerage }: MonthDetail) => Boolean(brokerage && brokerage.missing > 0);
// Who left the rental receives nothing else.
const landlordsNow = ({ landlords }: MonthDetail) => landlords.filter(({ isLandlord }) => isLandlord);
function onlyLandlord(month: MonthDetail) {
  const [first, ...others] = landlordsNow(month);
  return first && others.length === 0 ? first.id : "";
}

function sharesText(month: MonthDetail) {
  if (landlordsNow(month).length < 2) return undefined;
  if (month.haveSharesChanged) return "As porcentagens mudaram depois de um repasse deste mês. Confira o valor de cada um.";
  return hasProposals(month)
    ? "Sugerido pela porcentagem de cada um. Você pode mudar o valor."
    : "O sistema não calcula a parte de cada um.";
}

// Without the reviews nothing of the month goes to Financeiro by itself. Of a transfer, only of the last one, or the fee would
// be counted at each.
function feeLeft({ amount, kind, reason }: NewRecord, { earnedFee, isToCheck, missing, toTransfer, way }: MonthDetail) {
  if (kind === "fee" && reason === "administration") {
    return "Ela não vai sozinha para o Financeiro. Se não veio pelo extrato, lance lá.";
  }
  const isLast = way === "account" && missing === 0 && !isToCheck && amount >= toTransfer;
  if (kind === "transfer" && isLast && earnedFee > 0) {
    return `A taxa do mês, ${reais(earnedFee)}, ficou com você e não vai sozinha para o Financeiro. Se ainda não lançou, lance lá à mão.`;
  }
}

export function MonthRecordForm({
  start,
  kind,
  code,
  readAgain,
  save,
  ...props
}: MonthFormProps & {
  kind: RecordKind;
  // Of the property: the sheet has no name of a person in its title.
  code: string;
  // `month` is the one whose amounts were on the screen.
  save: (record: NewRecord, actionId: string, month: MonthDetail) => Promise<unknown>;
}) {
  const actionIdOf = useActionId();
  const onlyBrokerage = start.feeToReceive === 0 && missesBrokerage(start);
  const chosen = {
    reason: "",
    feeKind: onlyBrokerage ? "brokerage" : "administration",
    landlord: onlyLandlord(start),
  } as const;
  const defaultValues: RecordValues = {
    ...chosen,
    day: businessDate(),
    amount: proposedAmount(kind, start, chosen),
    lateCharges: "",
    confirmsAdvance: false,
  };
  const { month, explain } = useMonth(start, readAgain, unconfirmed, follow);
  const texts = recordTexts(kind, month.way);
  const queryClient = useQueryClient();
  // Asked after the answer: the permission may be lost while the month is sent.
  const seesFinances = () =>
    queryClient
      .getQueryData<ReturnType<typeof useCurrentUser>["data"]>(currentUserKey)
      ?.workspace?.permissions.includes("finance:access");
  const landlords = landlordsNow(month);
  const form = useForm<RecordValues>({ resolver: zodResolver(recordSchema(kind, month)), defaultValues });
  const { clearErrors, control, formState, getValues, register, setValue } = form;
  const { errors } = formState;
  const [reason, feeKind] = useWatch({ control, name: ["reason", "feeKind"] });
  const proposed = useRef(defaultValues.amount);
  const missingId = useId();
  const onlyCharges = takesOnlyLateCharges(kind, month);
  const hasBrokerage = missesBrokerage(month);
  const paysOwner = kind === "transfer" || kind === "deduction";
  const billsId = useId();
  const bills = kind === "transfer" ? billsText(month) : undefined;
  const countedId = useId();
  const goesToReview = useCurrentUser().data?.rental_fees_enabled === true;
  const counted = countedText(kind, { feeKind, reason }, goesToReview);

  // It was given for the amount, the day and the person that were on the screen.
  function clearTick() {
    setValue("confirmsAdvance", false);
    clearErrors("confirmsAdvance");
  }

  // Follows the choice until the person types an amount.
  function propose(now = month) {
    clearTick();
    if (getValues("amount") !== proposed.current) return;
    proposed.current = proposedAmount(kind, now, getValues());
    setValue("amount", proposed.current, { shouldValidate: now === month && formState.isSubmitted });
  }

  // Only what is not there to choose any more leaves.
  function follow(now: MonthDetail) {
    if (!landlordsNow(now).some(({ id }) => id === getValues("landlord"))) setValue("landlord", onlyLandlord(now));
    if (!missesBrokerage(now)) {
      setValue("feeKind", "administration");
      if (getValues("reason") === "brokerage") setValue("reason", "");
    }
    propose(now);
  }

  return (
    <PropertyForm
      {...props}
      form={form}
      notice={texts.notice}
      whatIsLeft={(values) => (seesFinances() && !goesToReview ? feeLeft(toRecord(kind, month, values), month) : undefined)}
      submitLabel={texts.submit}
      unconfirmed={() => unconfirmed}
      explain={explain}
      before={before}
      save={(values) => {
        const record = toRecord(kind, month, values);
        return save(record, actionIdOf(record), month);
      }}
    >
      <div className="space-y-1 text-sm tabular-nums">
        <p className="text-muted-foreground">
          {code} · {monthText(month.month)}
        </p>
        <p id={missingId} className="font-semibold">
          {missingText(kind, month, { feeKind, reason })}
        </p>
        {bills && <p id={billsId}>{bills}</p>}
      </div>
      <Controller
        control={control}
        name="day"
        render={({ field: { onChange, ...field } }) => (
          <DateField
            {...field}
            label={texts.day}
            max={businessDate()}
            error={errors.day?.message}
            onChange={(day: string) => {
              clearTick();
              onChange(day);
            }}
          />
        )}
      />
      {kind === "transfer" && (
        <Controller
          control={control}
          name="landlord"
          render={({ field: { onChange, ...field } }) => (
            <RadioField
              {...field}
              legend="Para quem"
              help={sharesText(month)}
              options={landlords.map(({ id, name, proposed = 0, transferred }) => ({
                value: id,
                label: name,
                description:
                  landlords.length > 1
                    ? [
                        proposed > 0 && `Repasse sugerido: ${reais(proposed)}`,
                        transferred > 0 && `Já recebeu ${reais(transferred)} neste mês`,
                      ]
                        .filter(Boolean)
                        .join(" · ") || undefined
                    : undefined,
              }))}
              error={errors.landlord?.message}
              onValueChange={(id) => {
                onChange(id);
                propose();
              }}
              className="gap-0"
            />
          )}
        />
      )}
      {kind === "deduction" && (
        <FormField label="Motivo do desconto" error={errors.reason?.message}>
          {(field) => (
            <OptionSelect
              {...field}
              {...register("reason", { onChange: () => propose() })}
              options={deductions.filter(({ value }) => value !== "brokerage" || hasBrokerage)}
            />
          )}
        </FormField>
      )}
      {kind === "fee" && hasBrokerage && (
        <Controller
          control={control}
          name="feeKind"
          render={({ field: { onChange, ...field } }) => (
            <RadioField
              {...field}
              legend="Tipo"
              options={feeKinds}
              error={errors.feeKind?.message}
              onValueChange={(value) => {
                onChange(value);
                propose();
              }}
              className="gap-0"
            />
          )}
        />
      )}
      {counted && (
        <p id={countedId} className="text-sm">
          {counted}
        </p>
      )}
      {!onlyCharges && (
        <FormField
          label="Valor"
          help="Registre só o que já aconteceu. O sistema não movimenta dinheiro."
          error={errors.amount?.message}
        >
          {(field) => (
            <MoneyField
              {...field}
              aria-describedby={[field["aria-describedby"], missingId, bills && billsId, counted && countedId].filter(Boolean).join(" ")}
              {...register("amount", { onChange: clearTick })}
              onFocus={selectAll}
            />
          )}
        </FormField>
      )}
      {kind === "receipt" && (
        <FormField
          label={onlyCharges ? "Multa e juros" : "Multa e juros (opcional)"}
          help={`Não entra no valor do mês.${month.way === "account" ? " Vai para o proprietário e não tem taxa sua." : ""}${onlyCharges ? " Registre só o que já aconteceu. O sistema não movimenta dinheiro." : ""}`}
          error={errors.lateCharges?.message}
        >
          {(field) => (
            <MoneyField
              {...field}
              aria-describedby={onlyCharges ? `${field["aria-describedby"]} ${missingId}` : field["aria-describedby"]}
              {...register("lateCharges")}
              onFocus={selectAll}
            />
          )}
        </FormField>
      )}
      {paysOwner && (
        <ConfirmTick
          control={control}
          name="confirmsAdvance"
          // Only the API knows how much there is at that moment, and asks.
          isNeeded={false}
          label="Confirmo que adiantei o resto"
          hint={`${month.received <= month.returned ? "O inquilino ainda não pagou este mês. " : ""}Este valor passa do que há para repassar. O resto vai ficar como adiantado.`}
        />
      )}
    </PropertyForm>
  );
}

const typedAmounts = ({ amounts }: MonthDetail) => ({
  rent: formatMoney(amounts.rent),
  condominium: amounts.condominium === null ? "" : formatMoney(amounts.condominium),
  propertyTax: amounts.propertyTax === null ? "" : formatMoney(amounts.propertyTax),
  fee: formatMoney(amounts.fee),
});
const amountFields = ["rent", "condominium", "propertyTax", "fee"] as const;

export function MonthAmountsForm({
  start,
  readAgain,
  save,
  ...props
}: MonthFormProps & {
  // `month` is the one whose amounts were on the screen.
  save: (amounts: MonthAmounts, confirmsLower: boolean, actionId: string, month: MonthDetail) => Promise<unknown>;
}) {
  const actionIdOf = useActionId();
  const lostText = "Não deu para confirmar se os valores mudaram. Confira o mês antes de repetir.";
  const { month, explain } = useMonth(start, readAgain, lostText, follow);
  const { amounts } = month;
  const form = useForm<AmountValues>({
    resolver: zodResolver(amountsSchema(month)),
    defaultValues: { ...typedAmounts(start), confirmsLower: false },
  });
  const { clearErrors, control, formState, getValues, register, setValue } = form;
  const fields = [
    { name: "rent", label: "Aluguel deste mês", isShown: true, help: undefined },
    { name: "condominium", label: "Condomínio", isShown: amounts.condominium !== null, help: undefined },
    { name: "propertyTax", label: "IPTU", isShown: amounts.propertyTax !== null, help: undefined },
    {
      name: "fee",
      label: "Taxa de administração",
      isShown: true,
      help: `Não muda sozinha quando você muda o aluguel.${month.contractFee === amounts.fee ? "" : ` Pelo contrato, com os valores que o mês tem agora, seria ${reais(month.contractFee)}.`}`,
    },
  ] as const;
  function clearTick() {
    setValue("confirmsLower", false);
    clearErrors("confirmsLower");
  }
  // What the person did not touch takes the new amount, or saving would undo the change of somebody else.
  function follow(now: MonthDetail) {
    const shown = typedAmounts(month);
    const next = typedAmounts(now);
    for (const name of amountFields) if (getValues(name) === shown[name]) setValue(name, next[name]);
    clearTick();
  }
  return (
    <PropertyForm
      {...props}
      form={form}
      notice="Valores do mês alterados."
      submitLabel="Salvar valores"
      unconfirmed={() => lostText}
      explain={explain}
      before={before}
      save={(values) => {
        const { condominium = null, fee = 0, propertyTax = null, rent = 0 } = toAmounts(month, values);
        const next = { rent, condominium, propertyTax, fee };
        return save(next, values.confirmsLower, actionIdOf([next, values.confirmsLower]), month);
      }}
    >
      <div className="space-y-1 text-sm">
        <p>Muda só {monthText(month.month)}. O contrato continua igual.</p>
        <p className="text-muted-foreground">
          Use para um desconto combinado, um conserto pago pelo inquilino ou para dar o resto por perdoado.
        </p>
      </div>
      {fields.map(
        ({ help, isShown, label, name }) =>
          isShown && (
            <FormField key={name} label={label} help={help} error={formState.errors[name]?.message}>
              {(field) => <MoneyField {...field} {...register(name, { onChange: clearTick })} onFocus={selectAll} />}
            </FormField>
          ),
      )}
      <ConfirmTick
        control={control}
        name="confirmsLower"
        // Only the API knows what was already paid at that moment, and asks.
        isNeeded={false}
        label="Confirmo o novo valor"
        hint="O novo valor é menor do que já foi pago. A diferença fica como pago a mais."
      />
    </PropertyForm>
  );
}

const monthOptions = Array.from({ length: 12 }, (_, index) => {
  const value = String(index + 1).padStart(2, "0");
  const [name = ""] = monthText(`2027-${value}`).split(" ");
  return { value, label: name };
});

const chargeTexts = {
  previous: "De janeiro",
  current: "De fevereiro",
} satisfies Record<NonNullable<ControlChoices["charges"]>, string>;

function controlText(way: ControlStart["way"], goesToReview: boolean) {
  if (way === "account") {
    const notIncome = "O aluguel de um imóvel de outra pessoa, quando passa pela sua conta, não é receita sua.";
    return goesToReview
      ? `${notIncome} A sua taxa e a comissão da locação vão para Financeiro, em Taxas de aluguel, e só entram no livro quando você confirmar.`
      : `${notIncome} No Financeiro, lance só a sua taxa e, se houver, a comissão da locação.`;
  }
  return goesToReview
    ? "Quando você registrar a sua taxa ou a comissão da locação, ela vai para Financeiro, em Taxas de aluguel, e só entra no livro quando você confirmar."
    : "O controle não lança nada no Financeiro. Quando receber a sua taxa ou a comissão da locação, lance lá só se ela não veio pelo extrato.";
}

export function RentalControlForm({
  start,
  save,
  propertyId,
  recordId,
  about,
  ...props
}: PropertyFormProps<ControlStart> &
  Pick<MonthFormProps, "fieldNames"> & {
    propertyId: string;
    // Of the rental.
    recordId: string;
    about: Pick<MonthControl, "rental_version">;
    save: (choices: ControlChoices) => Promise<unknown>;
  }) {
  const [year = "", month = ""] = start.firstMonth.split("-");
  const form = useForm<ControlValues>({
    resolver: zodResolver(controlSchema(start)),
    defaultValues: {
      month,
      year,
      charges: start.charges ?? "",
      condominium: start.condominium ?? "",
      propertyTax: start.propertyTax ?? "",
      payersFrom: currentMonth(businessDate()),
    },
  });
  const { control, formState, register } = form;
  const { errors } = formState;
  const values = useWatch({ control }) as ControlValues;
  const { charges } = values;
  const goesToReview = useCurrentUser().data?.rental_fees_enabled === true;
  const isAsked = hasOtherPayers(start, values);
  const asked = isAsked && controlSchema(start).safeParse(values).success;
  const moves = useMonthMoves(propertyId, recordId, asked ? { control: about, choices: toControl(start, values) } : undefined);
  const movesRef = useRef<HTMLDivElement>(null);
  const firstYear = Number(start.startsIn.slice(0, 4));
  const lastYear = Math.max(Number(start.endsIn.slice(0, 4)), Number(year));
  const payers = payerOptions(start.way === "account" ? "broker" : "landlord");
  const questions = [
    { name: "condominium", legend: payerQuestions.condominium, isShown: start.hasCondominium },
    { name: "propertyTax", legend: payerQuestions.propertyTax, isShown: start.hasPropertyTax },
  ] as const;
  return (
    <PropertyForm
      {...props}
      form={form}
      notice={start.isOn ? "Controle ajustado." : "Controle mês a mês ligado."}
      submitLabel={start.isOn ? "Salvar" : "Começar controle"}
      unconfirmed={() => "Não deu para confirmar se o controle foi salvo. Confira na locação antes de tentar de novo."}
      recordId={recordId}
      before={() => sawMoves(movesRef, moves, asked)}
      save={(values) => save(toControl(start, values))}
    >
      <p className="text-sm">
        {start.isOn
          ? "Vale para os meses sem registro. Os que já têm registro não mudam."
          : "O sistema guarda o que você registrar. Ele não movimenta dinheiro nem emite boleto."}
      </p>
      <FieldSet className="gap-2">
        <FieldLegend variant="label" className="mb-1">
          A partir de qual mês?
        </FieldLegend>
        <p className="text-sm text-muted-foreground">Os meses anteriores não aparecem.</p>
        <div className="grid grid-cols-2 items-start gap-3 large-text:grid-cols-1">
          <FormField label="Mês" error={errors.month?.message}>
            {(field) => (
              <NativeSelect {...field} {...register("month")}>
                {monthOptions.map(({ value, label }) => (
                  <NativeSelectOption key={value} value={value}>
                    {label}
                  </NativeSelectOption>
                ))}
              </NativeSelect>
            )}
          </FormField>
          <FormField label="Ano">
            {(field) => (
              <NativeSelect {...field} {...register("year")}>
                {Array.from({ length: lastYear - firstYear + 1 }, (_, index) => String(firstYear + index)).map((value) => (
                  <NativeSelectOption key={value} value={value}>
                    {value}
                  </NativeSelectOption>
                ))}
              </NativeSelect>
            )}
          </FormField>
        </div>
      </FieldSet>
      {start.isChargeFixed && start.charges ? (
        <p className="text-sm">
          O aluguel que vence em fevereiro é o {start.charges === "previous" ? "de janeiro" : "de fevereiro"}. Para mudar,
          remova antes os registros dos meses.
        </p>
      ) : (
        <div className="space-y-2">
          <Controller
            control={control}
            name="charges"
            render={({ field: { onChange, ...field } }) => (
              <RadioField
                {...field}
                legend="O aluguel que vence em fevereiro é de qual mês?"
                options={[
                  { value: "previous", label: chargeTexts.previous, description: "Cobra o mês que terminou." },
                  { value: "current", label: chargeTexts.current, description: "Cobra o próprio mês." },
                ]}
                error={errors.charges?.message}
                onValueChange={onChange}
                className="gap-0"
              />
            )}
          />
          <p role="status" className="text-sm empty:sr-only">
            {charges === "current" && "A lei só permite cobrar adiantado em alguns casos. Confira o contrato."}
          </p>
        </div>
      )}
      {questions.map(
        ({ isShown, legend, name }) =>
          isShown && (
            <Controller
              key={name}
              control={control}
              name={name}
              render={({ field: { onChange, ...field } }) => (
                <RadioField
                  {...field}
                  legend={legend}
                  options={payers}
                  error={errors[name]?.message}
                  onValueChange={onChange}
                  className="gap-0"
                />
              )}
            />
          ),
      )}
      {isAsked && (
        <FromMonth
          label="Quem paga muda a partir de qual mês?"
          months={start.monthsToChangeFrom}
          error={errors.payersFrom?.message}
          {...register("payersFrom")}
        />
      )}
      <MonthMoves ref={movesRef} moves={moves} isAsked={asked} />
      {!start.isOn && (
        <p className="text-sm">{controlText(start.way, goesToReview)}</p>
      )}
    </PropertyForm>
  );
}
