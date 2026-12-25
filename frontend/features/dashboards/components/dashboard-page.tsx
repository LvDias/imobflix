"use client";

import { useMemo, useRef } from "react";
import Link from "next/link";
import { LayoutDashboard, RefreshCw } from "lucide-react";
import { parseAsString, useQueryState } from "nuqs";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useBooks, useNumbers } from "../api/use-dashboard";
import { resultsOf } from "../calculation";
import { readyPanel } from "../ready-panel";
import { PanelCardBox } from "./panel-card";

export function DashboardPage() {
  const { data: user } = useCurrentUser();
  const can = (permission: string) => user?.workspace?.permissions.includes(permission) ?? false;
  const seesFinance = can("finance:access");
  const seesDeals = can("customer:read");
  const books = useBooks(seesFinance);
  const [chosen, setChosen] = useQueryState("livro", parseAsString);
  const contentRef = useRef<HTMLDivElement>(null);
  const list = seesFinance ? books.data : undefined;
  const bookId = (list?.find(({ id }) => id === chosen) ?? list?.[0])?.id;
  const isChoosing = !user || (seesFinance && books.isPending);
  const failsAtBooks = seesFinance && books.isLoadingError;
  const isReady = !isChoosing && !failsAtBooks;

  const cards = useMemo(() => (isReady ? readyPanel({ bookId, seesDeals }) : []), [isReady, bookId, seesDeals]);
  const asked = useMemo(() => cards.flatMap((card) => ("asked" in card ? [{ id: card.id, ...card.asked }] : [])), [cards]);
  const numbers = useNumbers(asked);
  const results = useMemo(() => resultsOf(cards, numbers.data), [cards, numbers.data]);
  const failing = failsAtBooks ? books : numbers;
  const isTooSoon = failing.error instanceof ApiError && failing.error.status === 429;

  function readAgain() {
    contentRef.current?.focus();
    void failing.refetch();
  }

  return (
    <div className="space-y-6">
      <PageHeader
        title="Painel"
        actions={
          cards.length > 0 &&
          !numbers.isError && (
            <Button
              variant="outline"
              className="h-11 aria-disabled:opacity-50 md:h-9"
              aria-disabled={numbers.isFetching}
              onClick={numbers.isFetching ? undefined : () => void numbers.refetch()}
            >
              <RefreshCw aria-hidden />
              {numbers.isFetching && numbers.data ? "Atualizando…" : "Atualizar"}
            </Button>
          )
        }
      />
      {list && list.length > 1 && bookId && (
        <div className="md:max-w-80">
          <FormField label="Livro">
            {(control) => (
              <NativeSelect {...control} value={bookId} onChange={(event) => void setChosen(event.target.value)}>
                {list.map(({ id, name }) => (
                  <NativeSelectOption key={id} value={id}>
                    {name}
                  </NativeSelectOption>
                ))}
              </NativeSelect>
            )}
          </FormField>
        </div>
      )}
      <div ref={contentRef} tabIndex={-1} aria-busy={isChoosing || numbers.isFetching} className="space-y-4">
        {/* Not even the numbers of the last reading: this one may have failed because they are not of the person any more. */}
        {failsAtBooks || numbers.isError ? (
          <ErrorState
            description={
              isTooSoon
                ? "Muitas atualizações seguidas. Espere um minuto e tente de novo."
                : failsAtBooks
                  ? "Não foi possível carregar os seus livros."
                  : "Não foi possível ler os números do painel."
            }
            retrying={failing.isFetching}
            onRetry={readAgain}
          />
        ) : (
          <>
            {isReady && cards.length === 0 && !seesFinance && (
              <EmptyState
                icon={LayoutDashboard}
                title="Nada para mostrar no painel."
                description="Aqui aparecem os números dos negócios e do Financeiro, para quem abre essas áreas."
              />
            )}
            {bookId && <p className="text-sm text-muted-foreground">Em reais, só o que já foi efetivado.</p>}
            {isReady && seesFinance && !bookId && (
              <p className="text-sm text-muted-foreground">
                Os números do Financeiro aparecem aqui quando você tiver um livro.{" "}
                <Link href="/financeiro" className="text-primary underline underline-offset-4">
                  Abrir Financeiro
                </Link>
              </p>
            )}
            {cards.length > 0 && numbers.isPending && <span className="sr-only">Carregando…</span>}
            {cards.length > 0 && (
              <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-4">
                {cards.map((card) => (
                  <PanelCardBox
                    key={card.id}
                    card={card}
                    numbers={numbers.data?.find(({ id }) => id === card.id)}
                    result={results.get(card.id)}
                    isReading={numbers.isPending}
                  />
                ))}
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
