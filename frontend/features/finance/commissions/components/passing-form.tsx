"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { Money } from "@/components/shared/money-text";
import { Skeleton } from "@/components/ui/skeleton";
import { useCatalog, type Account } from "../../shared/api/use-catalog";
import { Fact, Facts } from "../../shared/components/facts";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { settleCommissionPartner, type DividedCommission, type Partner } from "../api/commissions";
import { passingSchema } from "../schemas/partner";

type Props = { commission: DividedCommission; partner: Partner; headingRef: HeadingRef; onClose: () => void };

export function PassingForm(props: Props) {
  return (
    <FinanceBlock
      query={useCatalog(props.commission.book.id)}
      errorText="Não foi possível carregar o formulário."
      skeleton={<Skeleton className="h-60 w-full" />}
    >
      {({ accounts }) => <Fields {...props} accounts={accounts} />}
    </FinanceBlock>
  );
}

function Fields({ commission, partner, headingRef, onClose, accounts }: Props & { accounts: Account[] }) {
  const today = businessDate();
  const form = useForm({
    resolver: zodResolver(passingSchema),
    defaultValues: { date: partner.date > today ? today : partner.date, account: "" },
  });
  return (
    <RecordForm
      form={form}
      recordId={`${commission.id}-passing`}
      onSave={(fields) => settleCommissionPartner(commission, fields)}
      done="Repasse registrado."
      saveLabel="Marcar como repassado"
      headingRef={headingRef}
      onClose={onClose}
    >
      <p className="text-sm">O sistema só registra. Quem paga o parceiro é você.</p>
      <Facts>
        <Fact label="Parceiro">{partner.name}</Fact>
        <Fact label="Valor">
          <Money cents={partner.share} />
        </Fact>
      </Facts>
      <Controller
        control={form.control}
        name="date"
        render={({ field, fieldState }) => (
          <DateField
            {...field}
            label="Data do repasse"
            help="O dia em que o dinheiro saiu da sua conta."
            error={fieldState.error?.message}
          />
        )}
      />
      {accounts.length > 0 && (
        <SelectField form={form} name="account" label="Conta (opcional)" options={optionsOf(accounts)} emptyLabel="Sem conta" />
      )}
    </RecordForm>
  );
}
