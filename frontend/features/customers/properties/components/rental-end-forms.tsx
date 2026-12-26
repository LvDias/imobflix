"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { businessDate, invalidDate, isValidDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { failureText } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Textarea } from "@/components/ui/textarea";
import { formatDay } from "@/features/customers/shared/components/dates";
import { text } from "@/features/customers/shared/schemas/text";
import { ApiError } from "@/lib/api/client";
import { usePenalty, useRentalWrites, type Rental } from "../api/use-rentals";
import { PropertyForm, type PropertyFormProps } from "./property-form";

export function RenewForm({ start: rental, propertyId, ...props }: PropertyFormProps<Rental> & { propertyId: string }) {
  const { changeEnd } = useRentalWrites(propertyId);
  const { ends_on: current } = rental;
  const form = useForm({
    resolver: zodResolver(
      z.object({
        ends_on: z
          .string()
          .refine(isValidDate, invalidDate)
          .refine(
            (day) => !isValidDate(day) || !current || day > current,
            current ? `O novo fim precisa ser depois de ${formatDay(current)}.` : invalidDate,
          ),
      }),
    ),
    defaultValues: { ends_on: "" },
  });
  const endsOn = useWatch({ control: form.control, name: "ends_on" });
  return (
    <PropertyForm
      {...props}
      form={form}
      recordId={rental.id}
      notice={`Locação renovada até ${isValidDate(endsOn) ? formatDay(endsOn) : ""}.`}
      submitLabel="Renovar"
      unconfirmed={() => "Não deu para confirmar se a locação foi renovada. Confira antes de tentar de novo."}
      before={async () => true}
      save={({ ends_on }) => changeEnd(rental, ends_on)}
    >
      <Controller
        control={form.control}
        name="ends_on"
        render={({ field, fieldState }) => (
          <DateField
            {...field}
            label="Novo fim"
            help={
              rental.kind === "vacation"
                ? "Temporada tem no máximo 90 dias, contando desde o início."
                : "O aluguel não muda. Se ele mudou, use depois Reajustar."
            }
            error={fieldState.error?.message}
          />
        )}
      />
    </PropertyForm>
  );
}

const endingSchema = (rental: Rental) =>
  z
    .object({
      ended_on: z
        .string()
        .refine(isValidDate, invalidDate)
        .refine((day) => !isValidDate(day) || day <= businessDate(), "A data do encerramento não pode ser depois de hoje.")
        .refine((day) => !isValidDate(day) || day >= rental.starts_on, "O encerramento não pode ser antes do início."),
      reason: text(500),
      agreed_penalty_cents: z.string(),
    })
    .superRefine(({ agreed_penalty_cents: agreed, ended_on }, context) => {
      if (mayHavePenalty(ended_on, rental) && agreed.trim() && parseMoney(agreed) === undefined)
        context.addIssue({ code: "custom", path: ["agreed_penalty_cents"], message: invalidMoney });
    });

// Only of a day that the ending takes.
const mayHavePenalty = (day: string, { starts_on, ends_on }: Rental) =>
  Boolean(ends_on && isValidDate(day) && day >= starts_on && day <= businessDate() && day < ends_on);

export function EndRentalForm({
  start: rental,
  propertyId,
  isSold,
  ...props
}: PropertyFormProps<Rental> & { propertyId: string; isSold: boolean }) {
  const { end } = useRentalWrites(propertyId);
  const form = useForm({
    resolver: zodResolver(endingSchema(rental)),
    defaultValues: { ended_on: "", reason: "", agreed_penalty_cents: "" },
  });
  const { control, formState, register } = form;
  const { errors } = formState;
  const [endedOn, agreed] = useWatch({ control, name: ["ended_on", "agreed_penalty_cents"] });
  const hasPenalty = mayHavePenalty(endedOn, rental);
  return (
    <PropertyForm
      {...props}
      form={form}
      recordId={rental.id}
      notice="Locação encerrada."
      submitLabel="Encerrar locação"
      pendingLabel="Encerrando…"
      unconfirmed={() => "Não deu para confirmar se a locação foi encerrada. Confira antes de tentar de novo."}
      before={async () => true}
      save={({ agreed_penalty_cents, ended_on, reason }) =>
        end(rental.id, {
          version: rental.version,
          ended_on,
          reason: reason || null,
          agreed_penalty_cents: (mayHavePenalty(ended_on, rental) && parseMoney(agreed_penalty_cents)) || null,
        })
      }
    >
      <Controller
        control={control}
        name="ended_on"
        render={({ field }) => (
          <DateField {...field} label="Data do encerramento" help="Hoje ou antes." error={errors.ended_on?.message} />
        )}
      />
      <FormField
        label="Motivo (opcional)"
        help="Não escreva dados de saúde nem de dinheiro das pessoas. O texto é apagado junto com os dados delas."
        error={errors.reason?.message}
      >
        {(field) => <Textarea {...field} {...register("reason")} />}
      </FormField>
      {hasPenalty && (
        <section className="space-y-3 border-t pt-4">
          <h3 className="text-base font-semibold">Multa proporcional</h3>
          <FormField
            label="Multa combinada (opcional)"
            help="A multa inteira do contrato."
            error={errors.agreed_penalty_cents?.message}
          >
            {(field) => <MoneyField {...field} {...register("agreed_penalty_cents")} />}
          </FormField>
          <Penalty propertyId={propertyId} rental={rental} endedOn={endedOn} agreed={parseMoney(agreed) || undefined} />
        </section>
      )}
      <p className="text-sm">
        {!isSold && "O imóvel vai para Fora do mercado. "}
        Você pode desfazer enquanto não registrar outra locação.
      </p>
    </PropertyForm>
  );
}

const plural = (months: string, one: string, many: string) => `${months.replace(".", ",")} ${Number(months) === 1 ? one : many}`;

function Penalty({
  propertyId,
  rental,
  endedOn,
  agreed,
}: {
  propertyId: string;
  rental: Rental;
  endedOn: string;
  agreed: number | undefined;
}) {
  // Not one request for each digit.
  const [asked, setAsked] = useState<{ ended_on: string; agreed_penalty_cents: number }>();
  useEffect(() => {
    const timer = setTimeout(
      () => setAsked(agreed ? { ended_on: endedOn, agreed_penalty_cents: agreed } : undefined),
      400,
    );
    return () => clearTimeout(timer);
  }, [agreed, endedOn]);
  const { data, error } = usePenalty(propertyId, rental, asked);
  const isCurrent = asked?.ended_on === endedOn && asked.agreed_penalty_cents === agreed;
  const penalty = isCurrent && data?.has_penalty ? data : undefined;
  return (
    <div className="space-y-1 text-sm">
      <div role="status" className="space-y-1 tabular-nums empty:sr-only">
        {penalty && typeof penalty.penalty_cents === "number" && (
          <>
            <p className="font-semibold">Multa pelo tempo que falta: R$ {formatMoney(penalty.penalty_cents)}</p>
            {penalty.months_left && penalty.total_months && agreed && (
              <p>
                R$ {formatMoney(agreed)} × {plural(penalty.months_left, "mês que falta", "meses que faltam")} ÷{" "}
                {plural(penalty.total_months, "mês de contrato", "meses de contrato")}.
              </p>
            )}
            {rental.term_started_on !== rental.starts_on && <p>Conta feita sobre o prazo da renovação.</p>}
          </>
        )}
        {isCurrent && error && (
          <p>
            {error instanceof ApiError && error.status === 422
              ? failureText(error)
              : "Não foi possível mostrar a conta agora. Ela é feita de novo ao encerrar."}
          </p>
        )}
      </div>
      <p className="text-muted-foreground">É só uma conta, não uma cobrança. Nada é enviado nem lançado.</p>
    </div>
  );
}
