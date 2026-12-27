"use client";

import { useMemo, useRef, useState } from "react";
import Link from "next/link";
import { LayoutDashboard, RefreshCw, SlidersHorizontal } from "lucide-react";
import { parseAsString, useQueryState } from "nuqs";
import { toast } from "sonner";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
import { canOpen, navItems } from "@/components/shared/nav-items";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useBooks, useCreditCards, useNumbers } from "../api/use-dashboard";
import { useSavedPanels, type Panel } from "../api/use-saved-panel";
import { resultsOf } from "../calculation";
import { askedOf, catalog, type Area } from "../catalog";
import { firstOf, rememberFirst } from "../panels";
import { readyPanel } from "../ready-panel";
import { FirstPanel, isBlank } from "./first-panel";
import { NewPanel } from "./new-panel";
import { panelGrid, PanelCardBox } from "./panel-card";
import { PanelEditor } from "./panel-editor";
import { PanelOptions } from "./panel-options";
import { PanelSwitch } from "./panel-switch";

export function DashboardPage() {
  const { data: user } = useCurrentUser();
  const can = (permission: string) => user?.workspace?.permissions.includes(permission) ?? false;
  const seesFinance = can("finance:access");
  const seesDeals = can("customer:read");
  const books = useBooks(seesFinance);
  const saved = useSavedPanels();
  // The panel that is being changed, whatever the address says meanwhile. Without an id it is the ready one.
  const [editing, setEditing] = useState<{ id?: string; name: string }>();
  const isEditing = editing !== undefined;
  const [address, setAddress] = useQueryState("painel", parseAsString);
  const [chosenFirst, setChosenFirst] = useState<string>();
  const [chosen, setChosen] = useQueryState("livro", parseAsString);
  const contentRef = useRef<HTMLDivElement>(null);
  const list = seesFinance ? books.data : undefined;
  const bookId = (list?.find(({ id }) => id === chosen) ?? list?.[0])?.id;
  const failsAtBooks = seesFinance && books.isLoadingError;
  const panels = saved.data ?? [];
  const firstId = chosenFirst ?? (user && panels.length > 1 ? firstOf(user) : undefined);
  const first = panels.find(({ id }) => id === firstId) ?? panels.at(0) ?? null;
  const openId = editing ? editing.id : address;
  const panel = panels.find(({ id }) => id === openId) ?? first;
  const name = panel?.name ?? "Painel";
  // Only the ready panel chooses one. An arranged panel already says which.
  const choosesCredit = Boolean(bookId) && saved.isSuccess && !panel;
  const { data: creditCards, isPending: isReadingCredit } = useCreditCards(choosesCredit ? bookId : undefined);
  const isChoosing = !user || saved.isPending || (seesFinance && books.isPending) || (choosesCredit && isReadingCredit);
  const isReady = !isChoosing && !failsAtBooks && !saved.isLoadingError;
  const opens: Record<Area, boolean> = {
    Financeiro: Boolean(bookId),
    Negócios: seesDeals,
    Clientes: seesDeals,
    Imóveis: navItems.some((item) => item.href === "/imoveis" && canOpen(item, user)),
    "Aluguéis do mês": user?.rental_months_enabled === true && can("customer:document"),
    "Cartão de crédito": Boolean(bookId),
  };
  const entries = catalog.filter(({ area }) => opens[area]);

  const cards = useMemo(() => (isReady ? (panel?.cards ?? readyPanel({ bookId, seesDeals, creditCards })) : []), [isReady, panel, bookId, seesDeals, creditCards]);
  const asked = useMemo(() => cards.flatMap(askedOf), [cards]);
  const numbers = useNumbers(asked);
  const results = useMemo(() => resultsOf(cards, numbers.data), [cards, numbers.data]);
  const failing = failsAtBooks ? books : saved.isLoadingError ? saved : numbers;
  // An arranged panel is shown as it was arranged, also without a number.
  const isFirst = !panel && cards.length > 0 && isBlank(numbers.data);
  const isTooSoon = failing.error instanceof ApiError && failing.error.status === 429;

  function readAgain() {
    contentRef.current?.focus();
    void failing.refetch();
  }

  const focusContent = () => contentRef.current?.focus();
  const reload = () => saved.refetch({ throwOnError: true });

  function endEditing(stay?: Panel) {
    setEditing(undefined);
    if (stay) void setAddress(stay.id);
    focusContent();
  }

  return (
    <div className="space-y-6">
      <PageHeader
        title={editing?.name ?? name}
        actions={
          isReady &&
          !isEditing && (
            <div className="flex flex-wrap gap-2 md:justify-end">
              {(entries.length > 0 || cards.length > 0) && (
                <Button variant="outline" className="h-11 md:h-9" onClick={() => setEditing({ id: panel?.id, name })}>
                  <SlidersHorizontal aria-hidden />
                  Editar painel
                </Button>
              )}
              {asked.length > 0 && !numbers.isError && (
            <Button
              variant="outline"
              className="h-11 aria-disabled:opacity-50 md:h-9"
              aria-disabled={numbers.isFetching}
              onClick={numbers.isFetching ? undefined : () => void numbers.refetch()}
            >
              <RefreshCw aria-hidden />
              {numbers.isFetching && numbers.data ? "Atualizando…" : "Atualizar"}
            </Button>
              )}
              {entries.length > 0 && (
                <NewPanel
                  panels={panels}
                  panel={panel}
                  sees={{ seesDeals, seesProperties: opens["Imóveis"], seesRentals: opens["Aluguéis do mês"] }}
                  books={list ?? []}
                  bookId={bookId}
                  onReload={reload}
                  onCreated={({ id }) => void setAddress(id, { history: "push" })}
                  onLand={focusContent}
                />
              )}
              {panel && (
                <PanelOptions
                  panels={panels}
                  panel={panel}
                  isFirst={panel === first}
                  onReload={reload}
                  onSaved={({ id }, opensFirst) => {
                    if (opensFirst && user) {
                      if (rememberFirst(user, id)) setChosenFirst(id);
                      else toast.warning("Este navegador não guardou qual painel abre primeiro.");
                    }
                    void setAddress(id);
                  }}
                  onRemoved={() => void setAddress(null)}
                  onLand={focusContent}
                />
              )}
            </div>
          )
        }
      />
      {panels.length > 1 && panel && !isEditing && (
        <PanelSwitch panels={panels} openId={panel.id} onOpen={(id) => void setAddress(id, { history: "push" })} />
      )}
      {list && list.length > 1 && bookId && !panel && !isEditing && (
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
        {isEditing ? (
          <PanelEditor
            start={cards}
            base={panel}
            entries={entries}
            books={list ?? []}
            bookId={bookId}
            asked={asked}
            numbers={numbers.isError ? undefined : numbers.data}
            isReading={numbers.isPending}
            onReload={reload}
            onEnd={endEditing}
          />
        ) : failsAtBooks || saved.isLoadingError || numbers.isError ? (
          <ErrorState
            description={
              isTooSoon
                ? "Muitas atualizações seguidas. Espere um minuto e tente de novo."
                : failsAtBooks
                  ? "Não foi possível carregar os seus livros."
                  : saved.isLoadingError
                    ? "Não foi possível abrir o seu painel."
                  : "Não foi possível ler os números do painel."
            }
            retrying={failing.isFetching}
            onRetry={readAgain}
          />
        ) : (
          <>
            {panel?.cards.length === 0 && (
              <EmptyState icon={LayoutDashboard} title="O painel está vazio." description="Toque em Editar painel para escolher o que ele mostra." />
            )}
            {isReady && !panel && cards.length === 0 && !seesFinance && (
              <EmptyState
                icon={LayoutDashboard}
                title="Nada para mostrar no painel."
                description="Aqui aparecem os números dos negócios e do Financeiro, para quem abre essas áreas."
              />
            )}
            {isFirst && <FirstPanel bookId={bookId} isOneOfMany={(list?.length ?? 0) > 1} seesFinance={seesFinance} seesDeals={seesDeals} writesDeals={can("customer:write")} />}
            {isReady && !isFirst && !panel && seesFinance && !bookId && (
              <p className="text-sm text-muted-foreground">
                Os números do Financeiro aparecem aqui quando você tiver um livro.{" "}
                <Link href="/financeiro" className="text-primary underline underline-offset-4">
                  Abrir Financeiro
                </Link>
              </p>
            )}
            {asked.length > 0 && numbers.isPending && <span className="sr-only">Carregando…</span>}
            {cards.length > 0 && !isFirst && (
              <div className={panelGrid}>
                {cards.map((card) => (
                  <PanelCardBox
                    key={card.id}
                    card={card}
                    books={list ?? []}
                    numbers={numbers.data?.find(({ id }) => id === card.id)}
                    result={results.get(card.id)}
                    isReading={numbers.isPending}
                    isReady={!panel}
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
