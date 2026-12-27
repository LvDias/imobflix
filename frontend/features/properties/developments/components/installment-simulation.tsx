"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { formatDay } from "@/components/shared/dates";
import { FormField } from "@/components/shared/form-field";
import { FormSheet } from "@/components/shared/form-sheet";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Value, Values } from "@/components/shared/values";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { Development, FloorPlan } from "../api/use-developments";
import { daysText, expiredText } from "../format";
import { hasPricesInForce } from "../prices-in-force";
import {
  installmentsText,
  simulationSchema,
  toSimulation,
  type Simulation,
  type SimulationValues,
} from "../schemas/installments";

type Price = NonNullable<FloorPlan["price"]>;

export function InstallmentSimulation({
  development,
  plan: { id, name, price },
  ...sheet
}: {
  development: Development;
  plan: Pick<FloorPlan, "id" | "name" | "price">;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const { price_list: list } = development;
  const notice = listNotice(development);
  return (
    <FormSheet {...sheet} title={`Simular parcelas: ${name}`}>
      <div className="space-y-2 text-sm tabular-nums">
        {price && <p className="text-base font-semibold">Preço na tabela: R$ {formatMoney(price.price_cents)}</p>}
        <p role="status" className="empty:sr-only">
          {!price && "Esta planta não tem mais preço na tabela."}
        </p>
        {list && <p className="text-muted-foreground">Tabela de {daysText(list)}</p>}
        {notice && (
          <Alert role="note">
            <TriangleAlert aria-hidden />
            <AlertDescription className="text-foreground">{notice}</AlertDescription>
          </Alert>
        )}
      </div>
      {price && (
        <>
          {/* Other amounts start over: the fields and the result would be of the old ones. */}
          <SimulationForm
            key={[id, price.price_cents, price.down_payment_cents, price.installment_cents].join()}
            price={price}
          />
          <p className="text-sm">
            É só uma simulação, sem juros nem correção. O que vale é a tabela da construtora: confirme com ela os valores
            e como o saldo é pago. Nada aqui é salvo nem enviado.
          </p>
        </>
      )}
    </FormSheet>
  );
}

function listNotice(development: Development) {
  const day = businessDate();
  const { next_price_list: next, price_list: list } = development;
  if (!list || hasPricesInForce(development, day)) return undefined;
  if (next && next.starts_on <= day) {
    return `Uma tabela nova começou em ${formatDay(next.starts_on)}. Atualize a página para usar os preços dela.`;
  }
  return list.ends_on && expiredText(list.ends_on);
}

function SimulationForm({ price }: { price: Price }) {
  const [result, setResult] = useState<Simulation>();
  const { formState, handleSubmit, register } = useForm<SimulationValues, unknown, Simulation>({
    resolver: zodResolver(simulationSchema(price.price_cents)),
    defaultValues: toSimulation(price),
  });
  const { errors } = formState;
  return (
    <form
      noValidate
      className="space-y-6"
      onChange={() => setResult(undefined)}
      onSubmit={(event) => void handleSubmit(setResult, () => setResult(undefined))(event)}
    >
      <FormField label="Entrada (opcional)" error={errors.down?.message}>
        {(field) => <MoneyField {...field} {...register("down")} />}
      </FormField>
      <FormField label="Quantas parcelas" error={errors.count?.message}>
        {(field) => (
          <Input {...field} {...register("count")} inputMode="numeric" autoComplete="off" className="tabular-nums" />
        )}
      </FormField>
      <FormField
        label="Parcela por mês (opcional)"
        help="Vazia, o que falta é dividido pelas parcelas."
        error={errors.installment?.message}
      >
        {(field) => <MoneyField {...field} {...register("installment")} />}
      </FormField>
      <Button type="submit" className="h-11 w-full">
        Simular
      </Button>
      <div role="status">
        {result && (
          <div className="space-y-4">
            <Values>
              <Value label="Entrada">R$ {formatMoney(result.down)}</Value>
              <Value label="Parcelas">{installmentsText(result)}</Value>
              <Value label="Total das parcelas">R$ {formatMoney(result.installments)}</Value>
              <Value label="Saldo a pagar">R$ {formatMoney(result.balance)}</Value>
            </Values>
            <p className="text-sm">Sem juros nem correção.</p>
          </div>
        )}
      </div>
    </form>
  );
}
