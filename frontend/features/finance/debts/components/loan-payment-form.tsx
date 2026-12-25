"use client";

import { useState } from "react";
import Link from "next/link";
import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Controller, useForm } from "react-hook-form";
import type { z } from "zod";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Skeleton } from "@/components/ui/skeleton";
import { useCatalog, type Category } from "../../shared/api/use-catalog";
import { FinanceBlock } from "../../shared/components/finance-block";
import { isConflict, isStale, RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { loansQuery, payLoan, type Loan } from "../api/debts";
import { loanPaymentSchema } from "../schemas/debts";

type Props = { bookId: string; loan: Loan; headingRef: HeadingRef; onClose: () => void };

const paidText = ({ remaining_installments: left }: Loan) => {
  if (left === 0) return "Parcela registrada. Empréstimo quitado.";
  return `Parcela registrada. ${left === 1 ? "Falta" : "Faltam"} ${left}.`;
};

export function LoanPaymentForm(props: Props) {
  const { href } = useFinanceAddress();
  return (
    <FinanceBlock
      query={useCatalog(props.bookId)}
      errorText="Não foi possível carregar o formulário."
      skeleton={<Skeleton className="h-60 w-full" />}
    >
      {({ categories }) => {
        const expenses = categories.filter(({ group }) => group === "expense");
        if (expenses.length > 0) return <Fields {...props} categories={expenses} />;
        return (
          <p className="text-sm">
            Este livro ainda não tem categorias de gasto.{" "}
            <Link
              href={href("/financeiro/ajustes", { secao: "categorias" })}
              className="text-primary underline underline-offset-4"
            >
              Ir para categorias
            </Link>
          </p>
        );
      }}
    </FinanceBlock>
  );
}

function Fields({ bookId, loan, headingRef, onClose, categories }: Props & { categories: Category[] }) {
  const client = useQueryClient();
  const [seen, setSeen] = useState(loan);
  const [recorded, setRecorded] = useState<number>();
  const number = seen.paid_installments + 1;
  const form = useForm({
    resolver: zodResolver(loanPaymentSchema),
    defaultValues: {
      amount: formatMoney(loan.installment),
      date: businessDate(),
      category: categories.find(({ name }) => name === "Amortização")?.id ?? "",
    },
  });

  const pay = async (values: z.output<typeof loanPaymentSchema>) => {
    try {
      return await payLoan(bookId, seen, { ...values, number });
    } catch (failure) {
      if (failure instanceof Error && isConflict(failure) && !isStale(failure)) {
        const fresh = await client.fetchQuery(loansQuery(bookId)).catch(() => undefined);
        const current = fresh?.data.find(({ id }) => id === seen.id);
        if (current && current.paid_installments >= number) {
          setSeen(current);
          setRecorded(number);
        }
      }
      throw failure;
    }
  };

  return (
    <RecordForm
      form={form}
      onSave={pay}
      done={paidText}
      saveLabel={`Registrar parcela ${number}`}
      headingRef={headingRef}
      onClose={onClose}
    >
      <p className="text-sm font-semibold">
        {recorded
          ? `A parcela ${recorded} já foi registrada. A próxima é a ${number} de ${seen.total_installments}.`
          : `Parcela ${number} de ${seen.total_installments}`}
      </p>
      <FormField label="Valor pago em reais" error={form.formState.errors.amount?.message}>
        {(control) => <MoneyField {...control} {...form.register("amount")} />}
      </FormField>
      <Controller
        control={form.control}
        name="date"
        render={({ field, fieldState }) => (
          <DateField
            {...field}
            label="Data do pagamento"
            help="O dia em que o dinheiro saiu da conta."
            error={fieldState.error?.message}
          />
        )}
      />
      <SelectField form={form} name="category" label="Categoria" options={optionsOf(categories)} />
      <div className="space-y-2 text-sm text-muted-foreground">
        <p>Cria um gasto e reduz o saldo devedor.</p>
        <p>
          Se esta parcela já entrou pela importação do extrato, não registre de novo: edite o empréstimo, mude “Parcelas já
          pagas” para {number}
          {number < seen.total_installments && " e atualize “Vencimento da próxima parcela”"}.
        </p>
      </div>
    </RecordForm>
  );
}
