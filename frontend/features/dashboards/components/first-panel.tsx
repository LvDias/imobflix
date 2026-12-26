import Link from "next/link";
import { LayoutDashboard } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";
import type { Numbers } from "../api/use-dashboard";

const isZero = (value: number | null | undefined) => !value;

/** Everything was read, and there is no number at all. A month that starts without one still has the month before. */
export const isBlank = (numbers: Numbers[] | undefined) =>
  Boolean(numbers?.length) &&
  numbers!.every(
    ({ state, columns, rows, undated, credit_card }) =>
      state === "ok" &&
      !undated &&
      !credit_card &&
      columns.every(({ total, previous_total }) => total === 0 && isZero(previous_total)) &&
      !rows?.some(({ values }) => values.some((value) => value !== 0)),
  );

/** In place of a page of zeros, for who has just started: what fills the panel, and where it begins. */
export function FirstPanel({
  bookId,
  isOneOfMany,
  seesFinance,
  seesDeals,
  writesDeals,
}: {
  bookId?: string;
  // Another book may have numbers.
  isOneOfMany: boolean;
  seesFinance: boolean;
  seesDeals: boolean;
  writesDeals: boolean;
}) {
  const fills = [seesFinance && "lançamentos", seesDeals && "negócios"].filter(Boolean).join(" e ");
  const button = "h-11 md:h-9";
  return (
    <EmptyState
      icon={LayoutDashboard}
      title={`Ainda não há números para mostrar${isOneOfMany ? " neste livro" : ""}.`}
      description={`O painel se preenche sozinho com os seus ${fills}.${seesFinance ? " Do Financeiro, só conta o que já foi efetivado." : ""}`}
      action={
        <div className="flex flex-wrap justify-center gap-2">
          {writesDeals && (
            <Button asChild className={button}>
              <Link href="/negocios?novo=1">Novo negócio</Link>
            </Button>
          )}
          {seesFinance && (
            <Button asChild variant={writesDeals ? "outline" : "default"} className={button}>
              {bookId ? (
                <Link href={`/financeiro/lancamentos?livro=${bookId}&novo=1`}>Novo lançamento</Link>
              ) : (
                <Link href="/financeiro">Abrir Financeiro</Link>
              )}
            </Button>
          )}
        </div>
      }
    />
  );
}
