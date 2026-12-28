"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm, useWatch } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { useFormSteps } from "@/components/shared/form-steps";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Money } from "@/components/shared/money-text";
import { StateSelect } from "@/components/shared/option-select";
import { formatPercentage, parsePercentage } from "@/components/shared/percentage";
import { RadioField } from "@/components/shared/radio-field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { useCatalog, type Category } from "../../shared/api/use-catalog";
import { Fact, Facts } from "../../shared/components/facts";
import { FinanceBlock } from "../../shared/components/finance-block";
import { NoCategories } from "../../shared/components/no-categories";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { TextField } from "../../shared/components/text-field";
import { removeCommissionPartner, saveCommissionPartner, type DividedCommission, type PartnerFields } from "../api/commissions";
import { partnerSchema, readShare, type PartnerInput } from "../schemas/partner";
import { removalOfPartner } from "../texts";

type Props = { commission: DividedCommission; headingRef: HeadingRef; onClose: () => void };

const suggestedCategory = "Pessoas";
const shareOptions = [
  { value: "percentage", label: "Porcentagem" },
  { value: "amount", label: "Valor em reais" },
];

const fieldsOfSteps = [
  ["name", "creci", "creci_state"],
  ["typed", "percentage", "amount", "date", "category"],
] as const;

export function PartnerForm(props: Props) {
  return (
    <FinanceBlock
      query={useCatalog(props.commission.book.id)}
      errorText="Não foi possível carregar o formulário."
      skeleton={<Skeleton className="h-96 w-full" />}
    >
      {({ categories }) => {
        const expenses = categories.filter(({ group }) => group === "expense");
        return expenses.length > 0 ? <Fields {...props} categories={expenses} /> : <NoCategories group="expense" />;
      }}
    </FinanceBlock>
  );
}

function Fields({ commission, headingRef, onClose, categories }: Props & { categories: Category[] }) {
  const { amount: total, partner } = commission;
  const typedBefore = parsePercentage(partner?.percentage?.replace(".", ",") ?? "");
  const form = useForm<PartnerInput, unknown, PartnerFields>({
    resolver: zodResolver(partnerSchema(total)),
    defaultValues: {
      name: partner?.name ?? "",
      creci: partner?.creci ?? "",
      creci_state: partner?.creci_state ?? "",
      typed: partner && typedBefore === undefined ? "amount" : "percentage",
      percentage: typedBefore === undefined ? "" : formatPercentage(typedBefore),
      amount: partner ? formatMoney(partner.share) : "",
      category: categories.find(({ id, name }) => (partner ? id === partner.category : name === suggestedCategory))?.id ?? "",
      date: partner?.date ?? businessDate(),
    },
  });
  const steps = useFormSteps(form, fieldsOfSteps);
  const { control, formState, register } = form;
  const { errors } = formState;
  const [typed, percentage, amount] = useWatch({ control, name: ["typed", "percentage", "amount"] });
  const share = readShare({ typed, percentage, amount }, total);

  const who = (
    <>
      <p className="text-sm">
        Só para corretor com CRECI, e só quando você recebe a comissão inteira. Se o parceiro recebe direto do cliente, não
        registre aqui.
      </p>
      <TextField form={form} name="name" label="Nome do parceiro" />
      <div className="grid grid-cols-1 items-start gap-x-2 gap-y-6 min-[360px]:grid-cols-2 large-text:grid-cols-1">
        <TextField form={form} name="creci" label="Número do CRECI" />
        <FormField label="Estado do CRECI" error={errors.creci_state?.message}>
          {(field) => <StateSelect {...field} {...register("creci_state")} />}
        </FormField>
      </div>
    </>
  );
  const part = (
    <>
      <Controller
        control={control}
        name="typed"
        render={({ field: { value, onChange } }) => (
          <RadioField
            legend="Parte do parceiro em"
            className="flex flex-wrap gap-x-6 gap-y-0"
            value={value}
            onValueChange={onChange}
            options={shareOptions}
          />
        )}
      />
      {typed === "percentage" ? (
        <FormField key="percentage" label="Parte do parceiro em %" error={errors.percentage?.message}>
          {(field) => (
            <Input {...field} {...register("percentage")} autoComplete="off" inputMode="decimal" className="tabular-nums" />
          )}
        </FormField>
      ) : (
        <FormField key="amount" label="Parte do parceiro em reais" error={errors.amount?.message}>
          {(field) => <MoneyField {...field} {...register("amount")} />}
        </FormField>
      )}
      <Facts>
        <Fact label="Comissão">
          <Money cents={total} />
        </Fact>
        <Fact label="Parte do parceiro">{share.problem === undefined ? <Money cents={share.cents} /> : "–"}</Fact>
        <Fact label="Sua parte">{share.problem === undefined ? <Money cents={total - share.cents} /> : "–"}</Fact>
      </Facts>
      <Controller
        control={control}
        name="date"
        render={({ field, fieldState }) => (
          <DateField {...field} label="Repassar em" help="O dia em que você pretende pagar." error={fieldState.error?.message} />
        )}
      />
      <SelectField form={form} name="category" label="Categoria do gasto" options={optionsOf(categories)} />
      <p className="text-sm text-muted-foreground">
        A parte do parceiro entra como um gasto a repassar no livro {commission.book.name}. Se você já lançou este gasto,
        cancele aquele lançamento antes, para não contar duas vezes.
      </p>
    </>
  );

  return (
    <RecordForm
      form={form}
      recordId={`${commission.id}-partner`}
      onSave={(fields) => saveCommissionPartner(commission, fields)}
      done="Parte do parceiro registrada."
      saveLabel="Salvar parceiro"
      removal={partner ? { ...removalOfPartner, run: () => removeCommissionPartner(commission) } : undefined}
      steps={
        partner
          ? undefined
          : {
              control: steps,
              items: [
                { title: "Quem é o parceiro", content: who },
                { title: "A parte do parceiro", content: part },
              ],
            }
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      {partner && (
        <>
          {who}
          {part}
        </>
      )}
    </RecordForm>
  );
}
