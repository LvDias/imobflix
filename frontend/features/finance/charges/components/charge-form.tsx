"use client";

import { useId } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm, useFormState, useWatch, type FieldPath, type UseFormReturn } from "react-hook-form";
import type { z } from "zod";
import { businessDate, isValidDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCatalog, type Catalog } from "../../shared/api/use-catalog";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { capitalize, monthName } from "../../shared/periods";
import { billingDaySchema } from "../../shared/schemas/fields";
import { registerCharge, updateCharge, useCharges, type Charge, type ChargeFields, type ChargeList } from "../api/charges";
import { countLate, firstDueAfter, firstDueFrom, noticeFor, shownDate } from "../schedule";
import { chargeSchema, paymentMethods } from "../schemas/charge";
import { SavedCharge } from "./saved-charge";

type Props = {
  bookId: string;
  charge?: Charge;
  headingRef: HeadingRef;
  onPay: () => void;
  onClose: () => void;
};
type Input = z.input<typeof chargeSchema>;
type Form = UseFormReturn<Input, unknown, ChargeFields>;
type Option = { value: string; label: string };

const months = Array.from({ length: 12 }, (_, index) => ({
  value: String(index + 1),
  label: capitalize(monthName(index + 1)),
}));
const frequencyOptions = [
  { value: "monthly", label: "Mensal" },
  { value: "yearly", label: "Anual" },
];
const optionsOf = (records: { id: string; name: string }[]) => records.map(({ id, name }) => ({ value: id, label: name }));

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

function Fields({
  bookId,
  charge,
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
    },
  });
  const { isDirty } = useFormState({ control: form.control });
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

  return (
    <RecordForm
      form={form}
      onSave={(fields) =>
        charge ? updateCharge(charge, fields) : registerCharge(bookId, { ...fields, action_id: actionId(fields) })
      }
      done="Cobrança salva."
      headingRef={headingRef}
      onClose={onClose}
    >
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
      <div className="grid grid-cols-2 items-start gap-4">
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
              ? "O aviso começa no mês anterior ao vencimento."
              : undefined
          }
          numeric
        />
      </div>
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
        help={charge && !charge.responsible ? "Quem era responsável não abre mais este livro. Escolha outra pessoa." : undefined}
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
      <NotifyField form={form} />
      <NextDates form={form} charge={charge} />
      {charge && isDirty && (
        <p className="border-t pt-6 text-sm text-muted-foreground">
          Salve ou cancele as mudanças para registrar ou desfazer pagamentos, desativar ou encerrar.
        </p>
      )}
      {charge && !isDirty && <SavedCharge charge={charge} onPay={onPay} onClose={onClose} />}
    </RecordForm>
  );
}

function SelectField({
  form,
  name,
  label,
  help,
  options,
  emptyLabel = "Escolha",
  onChange,
}: {
  form: Form;
  name: FieldPath<Input>;
  label: string;
  help?: string;
  options: Option[];
  emptyLabel?: string;
  onChange?: (value: string) => void;
}) {
  const { error } = form.getFieldState(name, form.formState);
  return (
    <FormField label={label} help={help} error={error?.message}>
      {(control) => (
        <NativeSelect
          {...control}
          {...form.register(name, { onChange: (event: { target: { value: string } }) => onChange?.(event.target.value) })}
        >
          <NativeSelectOption value="">{emptyLabel}</NativeSelectOption>
          {options.map((option) => (
            <NativeSelectOption key={option.value} value={option.value}>
              {option.label}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

function NotifyField({ form }: { form: Form }) {
  const id = useId();
  return (
    <div className="space-y-1">
      <div className="flex items-center gap-2">
        <Controller
          control={form.control}
          name="notify"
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
          Avisar
        </Label>
      </div>
      <p id={`${id}-help`} className="text-sm text-muted-foreground">
        Um e-mail por dia ao responsável, do dia do aviso até o pagamento. O e-mail não mostra valores.
      </p>
    </div>
  );
}

function NextDates({ form, charge }: { form: Form; charge?: Charge }) {
  const [frequency, month, dueDay, noticeDay, paidUntil, notify] = useWatch({
    control: form.control,
    name: ["frequency", "month", "due_day", "notice_day", "paid_until", "notify"],
  });
  return (
    <div aria-live="polite" className="text-sm empty:hidden">
      {textOfDates()}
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
      return <p>O próximo vencimento será contado a partir do dia do cadastro.</p>;
    }
    const nextDue = paidUntil
      ? firstDueAfter(schedule, paidUntil)
      : ((countsFromRegistration && charge.next_due_date) || firstDueFrom(schedule, today));
    const late = !charge && paidUntil ? countLate(schedule, paidUntil, today) : 0;
    return (
      <>
        <p>
          Próximo vencimento: {shownDate(nextDue)}.
          {notify && ` Aviso a partir de ${shownDate(noticeFor(schedule, nextDue))}.`}
        </p>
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
