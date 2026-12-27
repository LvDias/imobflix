"use client";

import { useEffect, useId, useRef, useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert } from "lucide-react";
import { Controller, useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";
import type { z } from "zod";
import { businessDate, isValidDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FieldProblem } from "@/components/shared/field-problem";
import { FormField } from "@/components/shared/form-field";
import { useFormSteps } from "@/components/shared/form-steps";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { useCurrentUser } from "@/lib/session";
import { useCatalog, type Catalog } from "../../shared/api/use-catalog";
import { FinanceBlock } from "../../shared/components/finance-block";
import { Folded, type FoldedHandle } from "../../shared/components/folded";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { capitalize, monthName, shownDate } from "../../shared/periods";
import { billingDaySchema } from "../../shared/schemas/fields";
import { registerCharge, updateCharge, useCharges, type Charge, type ChargeFields, type ChargeList } from "../api/charges";
import { countLate, firstDueAfter, firstDueFrom, noticeFor } from "../schedule";
import { chargeSchema, paymentMethods } from "../schemas/charge";
import { frequencies, paidUntilText } from "./charge-facts";
import { SavedCharge } from "./saved-charge";

type Props = {
  bookId: string;
  charge?: Charge;
  // Whoever came from a payment that is already in the statement.
  startsAtPaidUntil?: boolean;
  headingRef: HeadingRef;
  onPay: () => void;
  onClose: () => void;
};
type Input = z.input<typeof chargeSchema>;
type Form = UseFormReturn<Input, unknown, ChargeFields>;

const mainFields = ["name", "amount", "frequency", "month", "due_day", "notice_day", "category"] as const;
const detailFields = ["subcategory", "payment_method", "card", "responsible", "paid_until", "notify", "enters_on_due"] as const;

const fieldsOfSteps = [
  ["name", "amount", "category"],
  ["frequency", "month", "due_day", "notice_day", ...detailFields],
] as const;

const months = Array.from({ length: 12 }, (_, index) => ({
  value: String(index + 1),
  label: capitalize(monthName(index + 1)),
}));
const frequencyOptions = [
  { value: "monthly", label: "Mensal" },
  { value: "yearly", label: "Anual" },
];

export function ChargeForm(props: Props) {
  const block = { errorText: "Não foi possível carregar o formulário.", skeleton: <FormSkeleton /> };
  const catalog = useCatalog(props.bookId);
  const charges = useCharges(props.bookId);
  return (
    <FinanceBlock {...block} query={catalog}>
      {(choices) => (
        <FinanceBlock {...block} query={charges}>
          {({ responsibles }) => <Fields {...props} catalog={choices} responsibles={responsibles} />}
        </FinanceBlock>
      )}
    </FinanceBlock>
  );
}

const noticeHelp = "A partir deste dia, ela aparece no Início.";

function Fields({
  bookId,
  charge,
  startsAtPaidUntil = false,
  headingRef,
  onPay,
  onClose,
  catalog,
  responsibles,
}: Props & { catalog: Catalog; responsibles: ChargeList["responsibles"] }) {
  const categories = catalog.categories.filter(({ group }) => group === "expense");
  const stillIn = (records: { id: string }[], chosen: { id: string } | null | undefined) =>
    records.some(({ id }) => id === chosen?.id) ? (chosen?.id ?? "") : "";
  const me = responsibles.find(({ is_current_user }) => is_current_user);
  const actionId = useActionId();
  const { data: user } = useCurrentUser();
  const mayEnter = user?.auto_charges_enabled ?? false;
  const form: Form = useForm<Input, unknown, ChargeFields>({
    resolver: zodResolver(chargeSchema),
    defaultValues: {
      name: charge?.name ?? "",
      amount: charge ? formatMoney(charge.amount) : "",
      frequency: charge?.frequency ?? "monthly",
      month: String(charge?.month ?? ""),
      due_day: String(charge?.due_day ?? ""),
      notice_day: String(charge?.notice_day ?? ""),
      category: stillIn(categories, charge?.category),
      subcategory: stillIn(catalog.subcategories, charge?.subcategory),
      payment_method: charge?.payment_method ?? "pix",
      card: stillIn(catalog.cards, charge?.card),
      responsible: charge ? stillIn(responsibles, charge.responsible) : (me?.id ?? ""),
      paid_until: charge?.paid_until ?? "",
      notify: charge?.notify ?? true,
      enters_on_due: charge?.enters_on_due ?? false,
    },
  });
  const steps = useFormSteps(form, fieldsOfSteps);
  const { isDirty } = useFormState({ control: form.control });
  const detailsRef = useRef<FoldedHandle>(null);
  const outdatedId = useId();
  const [isOutdated, setOutdated] = useState(false);
  const { setFocus } = form;
  useEffect(() => {
    if (startsAtPaidUntil) setFocus("paid_until");
  }, [startsAtPaidUntil, setFocus]);
  const [frequency, category, method, dueDay, noticeDay] = useWatch({
    control: form.control,
    name: ["frequency", "category", "payment_method", "due_day", "notice_day"],
  });
  const fitting = (categoryId: string) =>
    catalog.subcategories.filter((subcategory) => !subcategory.category || subcategory.category === categoryId);
  const subcategories = category ? fitting(category) : [];
  const emptyPaidUntil = !charge
    ? "começa no próximo vencimento."
    : charge.paid_until
      ? "recomeça de hoje."
      : "começa no dia do cadastro.";
  const removed = (records: { id: string }[], chosen: { id: string; name: string } | null | undefined) =>
    chosen && !stillIn(records, chosen) ? `“${chosen.name}” não está mais nos ajustes. Escolha outra opção.` : undefined;

  const withoutResponsible =
    charge && !charge.responsible ? "Quem era responsável não abre mais este livro. Escolha outra pessoa." : undefined;
  const gone = [
    removed(categories, charge?.category),
    removed(catalog.subcategories, charge?.subcategory),
    removed(catalog.cards, charge?.card),
    withoutResponsible,
  ].filter((text) => text !== undefined);

  const main = (
    <>
      <TextField
        form={form}
        name="name"
        label="Cobrança"
        help="Exemplos: aluguel, internet, anuidade do CRECI."
      />
      <FormField
        label="Valor de referência em reais"
        help="Você confirma o valor certo em cada pagamento."
        error={form.formState.errors.amount?.message}
      >
        {(control) => <MoneyField {...control} {...form.register("amount")} />}
      </FormField>
    </>
  );
  const schedule = (
    <>
      <Controller
        control={form.control}
        name="frequency"
        render={({ field: { value, onChange } }) => (
          <RadioField
            legend="Frequência"
            className="flex flex-wrap gap-x-6 gap-y-0"
            value={value}
            onValueChange={onChange}
            options={frequencyOptions}
          />
        )}
      />
      {frequency === "yearly" && <SelectField form={form} name="month" label="Mês" options={months} />}
      <div className="grid grid-cols-2 items-start gap-4 large-text:grid-cols-1">
        <TextField
          form={form}
          name="due_day"
          label="Dia do vencimento"
          help={Number(dueDay) > 28 ? "Nos meses mais curtos, vale o último dia." : undefined}
          numeric
        />
        <TextField
          form={form}
          name="notice_day"
          label="Dia do aviso"
          help={
            Number(dueDay) > 0 && Number(noticeDay) > Number(dueDay)
              ? `${noticeHelp} O aviso começa no mês anterior ao vencimento.`
              : noticeHelp
          }
          numeric
        />
      </div>
    </>
  );
  const categoryField = (
    <SelectField
      form={form}
      name="category"
      label="Categoria"
      help={removed(categories, charge?.category)}
      options={optionsOf(categories)}
      onChange={(id) => {
        const chosen = form.getValues("subcategory");
        if (!fitting(id).some((subcategory) => subcategory.id === chosen)) form.setValue("subcategory", "");
      }}
    />
  );
  const details = (
    <>
      {subcategories.length > 0 && (
        <SelectField
          form={form}
          name="subcategory"
          label="Subcategoria (opcional)"
          emptyLabel="Nenhuma"
          help={removed(catalog.subcategories, charge?.subcategory)}
          options={optionsOf(subcategories)}
        />
      )}
      <SelectField form={form} name="payment_method" label="Forma" options={paymentMethods} />
      {method === "credit_card" && (
        <SelectField
          form={form}
          name="card"
          label="Cartão"
          help={
            catalog.cards.length === 0
              ? "Este livro não tem cartão. Cadastre um em Ajustes."
              : removed(catalog.cards, charge?.card)
          }
          options={optionsOf(catalog.cards)}
        />
      )}
      <SelectField
        form={form}
        name="responsible"
        label="Responsável"
        help={withoutResponsible}
        options={responsibles.map(({ id, name, is_current_user }) => ({
          value: id,
          label: is_current_user ? `${name} (você)` : name,
        }))}
      />
      <Controller
        control={form.control}
        name="paid_until"
        render={({ field, fieldState }) => (
          <DateField
            {...field}
            label="Pago até (opcional)"
            help={`O último vencimento já pago. O atraso é contado a partir daqui. Se ficar vazio, a conta ${emptyPaidUntil}`}
            error={fieldState.error?.message}
          />
        )}
      />
      <CheckField
        form={form}
        name="notify"
        label="Avisar"
        help="Um e-mail por dia ao responsável, do dia do aviso até o pagamento. O e-mail não mostra valores."
      />
      {mayEnter && (
        <CheckField
          form={form}
          name="enters_on_due"
          label="Lançar sozinha no dia do vencimento"
          help={`${
            method === "credit_card"
              ? "Entra em Lançamentos como Aguardando, na fatura do cartão, com o valor de referência, e a cobrança passa ao próximo vencimento."
              : "Entra em Lançamentos como Aguardando, com o valor de referência. Quando pagar, registre o pagamento aqui."
          } Marque só se o valor for sempre o mesmo. O que venceu antes de hoje não entra.`}
        />
      )}
    </>
  );
  const bill = (
    <>
      {main}
      {categoryField}
    </>
  );
  const dates = (
    <>
      {schedule}
      <Folded
        ref={detailsRef}
        form={form}
        names={detailFields}
        label={() => (
          <span className="min-w-0 flex-1 wrap-anywhere">
            <span className="block font-semibold">Mais detalhes</span>{" "}
            <FilledDetails form={form} catalog={catalog} responsibles={responsibles} />
          </span>
        )}
      >
        {details}
      </Folded>
      <NextDates
        form={form}
        onPaidUntil={() => {
          detailsRef.current?.open();
          form.setFocus("paid_until");
        }}
      />
    </>
  );

  return (
    <RecordForm
      form={form}
      recordId={charge?.id}
      onSave={(typed) => {
        // Left out, the API keeps what is saved: the choice is not on the screen.
        const fields = mayEnter ? typed : { ...typed, enters_on_due: undefined };
        return charge ? updateCharge(charge, fields) : registerCharge(bookId, { ...fields, action_id: actionId(fields) });
      }}
      done="Cobrança salva."
      steps={
        charge
          ? undefined
          : {
              control: steps,
              items: [
                { title: "A conta", content: bill },
                { title: "Vencimento e aviso", content: dates },
              ],
            }
      }
      blockedBy={isOutdated ? outdatedId : undefined}
      headingRef={headingRef}
      onClose={onClose}
    >
      {charge && (
        <SavedCharge
          charge={charge}
          unsaved={isDirty}
          outdatedId={outdatedId}
          onOutdated={() => setOutdated(true)}
          onPay={onPay}
          onClose={onClose}
        >
          <Folded
            form={form}
            names={[...mainFields, ...detailFields]}
            startsOpen={startsAtPaidUntil}
            label={(open) => (
              <span className="min-w-0 flex-1 wrap-anywhere">
                <span className="block font-semibold">Dados da cobrança</span>{" "}
                {!open && (
                  <span className="block text-muted-foreground">
                    {isDirty ? "Mudanças não salvas" : `${paidUntilText(charge)} · ${frequencies[charge.frequency]}`}
                  </span>
                )}
                {!open &&
                  gone.map((text) => (
                    <span key={text} className="mt-1 flex items-start gap-1.5">
                      <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
                      <span className="min-w-0 flex-1">{text}</span>
                    </span>
                  ))}
              </span>
            )}
          >
            {main}
            {schedule}
            {categoryField}
            {details}
            <NextDates form={form} charge={charge} />
          </Folded>
        </SavedCharge>
      )}
    </RecordForm>
  );
}

function CheckField({
  form,
  name,
  label,
  help,
}: {
  form: Form;
  name: "notify" | "enters_on_due";
  label: string;
  help: string;
}) {
  const id = useId();
  const error = form.formState.errors[name]?.message;
  return (
    <div className="space-y-1">
      <div className="flex items-center gap-2">
        <Controller
          control={form.control}
          name={name}
          render={({ field: { value, onChange, onBlur, ref } }) => (
            <Checkbox
              ref={ref}
              id={id}
              aria-describedby={`${id}-help`}
              checked={value}
              onCheckedChange={(checked) => onChange(checked === true)}
              onBlur={onBlur}
            />
          )}
        />
        <Label htmlFor={id} className="min-h-11 flex-1">
          {label}
        </Label>
      </div>
      <p id={`${id}-help`} className="text-sm text-muted-foreground">
        {help}
      </p>
      {error && <FieldProblem>{error}</FieldProblem>}
    </div>
  );
}

function FilledDetails({
  form,
  catalog,
  responsibles,
}: {
  form: Form;
  catalog: Catalog;
  responsibles: ChargeList["responsibles"];
}) {
  const [subcategory, method, card, responsible, paidUntil, notify, entersOnDue] = useWatch({
    control: form.control,
    name: detailFields,
  });
  const nameIn = (records: { id: string; name: string }[], chosen: string | undefined) =>
    records.find(({ id }) => id === chosen)?.name;
  return (
    <span className="block text-muted-foreground">
      {[
        nameIn(catalog.subcategories, subcategory),
        paymentMethods.find(({ value }) => value === method)?.label,
        method === "credit_card" && nameIn(catalog.cards, card),
        nameIn(responsibles, responsible) ?? "Sem responsável",
        notify ? "Avisar por e-mail" : "Sem aviso",
        isValidDate(paidUntil ?? "") && `Pago até ${shownDate(paidUntil ?? "")}`,
        entersOnDue && "Entra sozinha",
      ]
        .filter(Boolean)
        .join(" · ")}
    </span>
  );
}

function NextDates({ form, charge, onPaidUntil }: { form: Form; charge?: Charge; onPaidUntil?: () => void }) {
  const { isDirty } = useFormState({ control: form.control });
  const [frequency, month, dueDay, noticeDay, paidUntil, notify] = useWatch({
    control: form.control,
    name: ["frequency", "month", "due_day", "notice_day", "paid_until", "notify"],
  });
  const dates = textOfDates();
  return (
    <div className="space-y-1 text-sm">
      <div aria-live="polite" className="empty:hidden">
        {dates}
      </div>
      {dates && !paidUntil && onPaidUntil && (
        <Button
          type="button"
          variant="link"
          className="h-auto min-h-11 justify-start px-0 text-left whitespace-normal underline"
          onClick={onPaidUntil}
        >
          Já pagou este vencimento? Informe em “Pago até”.
        </Button>
      )}
    </div>
  );

  function textOfDates() {
    const [due, notice] = [dueDay, noticeDay].map((day) => billingDaySchema.safeParse(day).data);
    if (!due || !notice || (frequency === "yearly" && !month)) return null;
    if (paidUntil && !isValidDate(paidUntil)) return null;
    const schedule = { month: frequency === "yearly" ? Number(month) : null, due_day: due, notice_day: notice };
    const today = businessDate();
    const isSameSchedule =
      charge?.due_day === due && charge.notice_day === notice && (charge.month ?? null) === schedule.month;
    const countsFromRegistration = charge && !charge.paid_until && !paidUntil;
    if (countsFromRegistration && !isSameSchedule) {
      // It counts from the month of that expense, which only the API works out.
      if (charge.waiting?.length) return null;
      return <p>O próximo vencimento será contado a partir do dia do cadastro.</p>;
    }
    const nextDue = paidUntil
      ? firstDueAfter(schedule, paidUntil)
      : ((countsFromRegistration && charge.next_due_date) || firstDueFrom(schedule, today));
    // The day changed, and the month already paid with the one before is due again. Not between monthly and yearly.
    const paidMonth = paidUntil.slice(0, 7);
    const isPaidMonthDue =
      charge &&
      paidUntil &&
      charge.due_day !== due &&
      (charge.month ?? null) === schedule.month &&
      nextDue.startsWith(paidMonth) &&
      firstDueFrom({ ...schedule, due_day: charge.due_day }, `${paidMonth}-01`) <= paidUntil;
    const late = !charge && paidUntil ? countLate(schedule, paidUntil, today) : 0;
    return (
      <>
        <p>
          {/* The top of the sheet still says what is saved. */}
          {charge && isDirty ? "Ao salvar, próximo" : "Próximo"} vencimento: {shownDate(nextDue)}.
          {notify && ` Aviso a partir de ${shownDate(noticeFor(schedule, nextDue))}.`}
        </p>
        {isPaidMonthDue && (
          <p>
            {capitalize(monthName(Number(paidMonth.slice(5))))} já foi pago com o dia {charge.due_day}. Para não pagar duas vezes, mude “Pago até” para {shownDate(nextDue)}.
          </p>
        )}
        {late > 0 && <p>Com esta data, a cobrança já começa com {late} em atraso.</p>}
      </>
    );
  }
}

function FormSkeleton() {
  return (
    <div className="space-y-6">
      {Array.from({ length: 5 }, (_, index) => (
        <Skeleton key={index} className="h-16 w-full" />
      ))}
    </div>
  );
}
