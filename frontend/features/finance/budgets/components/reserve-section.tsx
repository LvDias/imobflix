"use client";

import { useRef, useState } from "react";
import Link from "next/link";
import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown, CircleCheck } from "lucide-react";
import { useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { Meter } from "@/components/shared/meter";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import type { Book } from "../../shared/api/use-books";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { setReserveGoal, useReserve, type Reserve } from "../api/budgets";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { reserveSchema } from "../schemas/budgets";
import { averageMonthsText, coveredText, monthCount } from "./texts";

const missingTexts = {
  no_complete_month:
    "Ainda não dá para calcular a meta. Ela aparece depois do primeiro mês completo de gastos.",
  no_recent_expense:
    "Não dá para calcular a meta agora, porque não há gastos nos últimos 12 meses completos.",
};

export function ReserveSection({ book }: { book: Book }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <section aria-labelledby="reserva">
      <Card className="gap-4 p-4">
        <div>
          <h2 ref={headingRef} id="reserva" tabIndex={-1} className="text-base font-semibold">
            Reserva
          </h2>
          <p className="text-sm text-muted-foreground">Situação de hoje.</p>
        </div>
        <FinanceBlock
          query={useReserve(book.id)}
          errorText="Não foi possível carregar a reserva."
          skeleton={<Skeleton className="h-56 w-full" />}
        >
          {(reserve) => <ReserveContent book={book} reserve={reserve} headingRef={headingRef} />}
        </FinanceBlock>
      </Card>
    </section>
  );
}

type Props = { book: Book; reserve: Reserve; headingRef: HeadingRef };

function ReserveContent({ book, reserve, headingRef }: Props) {
  const { saved, months, target, missing_target } = reserve;
  const { href } = useFinanceAddress();
  return (
    <div className="space-y-4 text-sm">
      <p>
        <Money cents={saved} className="text-xl font-semibold" />
        {saved > 0 && " guardados"}
      </p>
      {saved === 0 && (
        <p>
          Nada guardado em investimentos de baixo risco hoje.{" "}
          <Link
            href={href("/financeiro/lancamentos", { livro: book.id, novo: "1" })}
            className="text-primary underline underline-offset-4"
          >
            Lance um
          </Link>{" "}
          para ele contar na reserva.
        </p>
      )}
      {target ? (
        <div className="space-y-2">
          <Meter value={saved} max={target.amount} />
          <p>
            Meta: <Money cents={target.amount} />, o equivalente a {monthCount(months)} de gastos.
          </p>
          {saved > 0 && <p>{coveredText(target.covered_months)}</p>}
          {target.missing > 0 ? (
            <p>
              Faltam <Money cents={target.missing} />
            </p>
          ) : (
            <p className="flex items-center gap-1.5 font-semibold">
              <CircleCheck className="size-4 text-success" aria-hidden />
              Meta atingida
            </p>
          )}
        </div>
      ) : (
        <div className="space-y-2">
          <p>{missingTexts[missing_target ?? "no_complete_month"]}</p>
          <p>Meta escolhida: {monthCount(months)} de gastos.</p>
        </div>
      )}
      <details className="group">
        <summary className="flex min-h-11 w-fit cursor-pointer list-none items-center gap-1 rounded-md focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring [&::-webkit-details-marker]:hidden">
          Como esta conta é feita
          <ChevronDown aria-hidden className="size-4 group-open:rotate-180" />
        </summary>
        <p className="text-muted-foreground">
          Conta os investimentos de baixo risco, menos os resgates, efetivados até hoje.
          {target && (
            <>
              {" "}
              Gasto médio usado: <Money cents={target.average_expense} /> por mês, {averageMonthsText(target)}.
            </>
          )}
        </p>
      </details>
      <RecordSheet
        trigger={
          <Button variant="outline" className="h-11 w-full md:h-9 md:w-auto" aria-label="Editar meta da reserva">
            Editar meta
          </Button>
        }
        title="Editar meta da reserva"
        description={`Livro: ${bookLabel(book)}`}
        headingRef={headingRef}
      >
        {(close) => <ReserveForm book={book} reserve={reserve} headingRef={headingRef} onClose={close} />}
      </RecordSheet>
    </div>
  );
}

function ReserveForm({ book, reserve, headingRef, onClose }: Props & { onClose: () => void }) {
  const [opened] = useState(reserve);
  const form = useForm({ resolver: zodResolver(reserveSchema), defaultValues: { months: String(opened.months) } });
  return (
    <RecordForm
      form={form}
      recordId={book.id}
      onSave={({ months }) => setReserveGoal(book.id, { months, version: opened.version ?? null })}
      done="Meta da reserva salva."
      headingRef={headingRef}
      onClose={onClose}
    >
      <FormField
        label="Meses de gastos"
        help="De 1 a 60. A meta é o gasto médio por mês vezes este número."
        error={form.formState.errors.months?.message}
      >
        {(control) => <Input {...control} {...form.register("months")} autoComplete="off" inputMode="numeric" />}
      </FormField>
    </RecordForm>
  );
}
