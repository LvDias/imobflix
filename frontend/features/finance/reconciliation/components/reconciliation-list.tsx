"use client";

import { useEffect, useEffectEvent, useRef, useState } from "react";
import Link from "next/link";
import { ArrowLeftRight, CircleCheck, Scale } from "lucide-react";
import { cn } from "cn";
import { EmptyState } from "@/components/shared/empty-state";
import { FormSheet } from "@/components/shared/form-sheet";
import { Money } from "@/components/shared/money-text";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import type { Entry } from "../../shared/api/entry-invoice";
import type { Book } from "../../shared/api/use-books";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { currentPeriod } from "../../shared/periods";
import { rowsPerPage, useReconciliation, type Reconciled, type Totals } from "../api/reconciliation";
import { MissingSideForm } from "./missing-side-form";
import { PairedRow } from "./paired-row";
import { focusAfterRow } from "./row-focus";
import { UnpairedRow } from "./unpaired-row";

type Missing = { entry: Entry; following: string[]; trigger: HTMLElement; opening: number };

export function ReconciliationList({
  company,
  personal,
  year,
  paired,
  contentRef,
}: {
  company: Book;
  personal: Book;
  year: number;
  paired: boolean;
  contentRef: React.RefObject<HTMLDivElement | null>;
}) {
  const { pagina, setAddress, href } = useFinanceAddress();
  const page = /^[1-9]\d{0,5}$/.test(pagina ?? "") ? Number(pagina) : 1;
  const query = useReconciliation(company.id, personal.id, { year, paired, page });
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [missing, setMissing] = useState<Missing>();
  const [open, setOpen] = useState(false);

  const total = query.data?.meta.total ?? 0;
  const pages = Math.max(1, Math.ceil(total / rowsPerPage));
  const isPastEnd = query.data?.data.length === 0 && total > 0 && !query.isPlaceholderData;
  useEffect(() => {
    if (isPastEnd) void setAddress({ pagina: pages === 1 ? null : String(pages) }, { history: "replace" });
  }, [isPastEnd, pages, setAddress]);

  const created = useRef<Missing>(null);
  const keepFocus = useEffectEvent(() => {
    if (!created.current) return;
    const { entry, following } = created.current;
    created.current = null;
    if (!open) focusAfterRow(entry.id, following, headingRef);
  });
  useEffect(() => keepFocus(), [query.data]);

  const openPage = (next: number) => {
    void setAddress({ pagina: next === 1 ? null : String(next) }, { history: "push" });
    headingRef.current?.focus();
  };

  return (
    <>
      <FinanceBlock
        query={query}
        errorText="Não foi possível carregar a conciliação."
        skeleton={<CardsSkeleton />}
      >
        {({ data, totals, paired: loadedPaired, year: loadedYear }) => {
          const isOtherYear = loadedYear !== year;
          if (totals.paired_count + totals.unpaired_count === 0) {
            return isOtherYear ? (
              <CardsSkeleton />
            ) : (
              <EmptyState
                icon={Scale}
                title={`Nenhuma retirada ou aporte em ${year}`}
                description="Quando a empresa tiver uma retirada ou um aporte neste ano, ele aparece aqui para você parear."
                action={
                  year === currentPeriod("year").year && (
                    <Button
                      variant="outline"
                      className="h-11 md:h-9"
                      onClick={() => {
                        void setAddress({ ano: String(year - 1), pagina: null }, { history: "push" });
                        contentRef.current?.focus();
                      }}
                    >
                      Ver {year - 1}
                    </Button>
                  )
                }
              />
            );
          }
          return (
            <div className="space-y-6">
              <Summary totals={totals} />
              <Views totals={totals} paired={paired} personalId={personal.id} />
              <section className="space-y-4">
                <h2 ref={headingRef} tabIndex={-1} className="sr-only">
                  {paired ? "Lançamentos pareados" : "Lançamentos sem par"}
                </h2>
                {loadedPaired !== paired || (data.length === 0 && (total > 0 || isOtherYear)) ? (
                  <CardsSkeleton />
                ) : data.length === 0 ? (
                  <NothingHere paired={paired} year={year} />
                ) : (
                  <>
                    <div aria-hidden className="hidden grid-cols-2 gap-6 px-4 text-sm font-semibold lg:grid">
                      <span>Empresa</span>
                      <span className="pl-6">{paired ? "Outro lado" : "Pessoal"}</span>
                    </div>
                    <ul className="space-y-4">
                      {data.map((item, index) => (
                        <Row
                          key={item.entry.id}
                          item={item}
                          company={company}
                          personal={personal}
                          paired={paired}
                          headingRef={headingRef}
                          following={data.slice(index + 1).map(({ entry }) => entry.id)}
                          onCreate={(chosen) => {
                            setMissing((last) => ({ ...chosen, opening: (last?.opening ?? 0) + 1 }));
                            setOpen(true);
                          }}
                        />
                      ))}
                    </ul>
                    {!paired && (
                      <p className="text-sm text-muted-foreground">
                        Não achou o par? Confira a data e o valor do lançamento{" "}
                        <Link
                          href={href("/financeiro/lancamentos", { livro: personal.id, mes: "todos" })}
                          className="text-primary underline underline-offset-4"
                        >
                          no livro pessoal
                        </Link>
                        .
                      </p>
                    )}
                    {pages > 1 && <Pagination page={page} totalPages={pages} total={total} onPageChange={openPage} />}
                  </>
                )}
              </section>
            </div>
          );
        }}
      </FinanceBlock>
      <FormSheet
        title="Criar o lado que falta"
        description={`Livro: ${bookLabel(personal)}`}
        open={open}
        startsAtTitle
        onOpenChange={setOpen}
        onCloseAutoFocus={() => {
          if (!missing) return;
          if (missing.trigger.isConnected) missing.trigger.focus();
          else focusAfterRow(missing.entry.id, missing.following, headingRef);
        }}
      >
        {missing && (
          <MissingSideForm
            key={missing.opening}
            entry={missing.entry}
            company={company}
            personal={personal}
            headingRef={headingRef}
            onCreated={() => {
              created.current = missing;
            }}
            onClose={() => setOpen(false)}
          />
        )}
      </FormSheet>
    </>
  );
}

function Row({
  item,
  company,
  personal,
  paired,
  headingRef,
  following,
  onCreate,
}: {
  item: Reconciled;
  company: Book;
  personal: Book;
  paired: boolean;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  following: string[];
  onCreate: (missing: Omit<Missing, "opening">) => void;
}) {
  const onLeft = () => focusAfterRow(item.entry.id, following, headingRef);
  return (
    <li className="space-y-4 rounded-xl border bg-card p-4 lg:grid lg:grid-cols-2 lg:gap-6 lg:space-y-0">
      {paired ? (
        <PairedRow item={item} personalId={personal.id} headingRef={headingRef} onLeft={onLeft} />
      ) : (
        <UnpairedRow
          item={item}
          company={company}
          personal={personal}
          onLeft={onLeft}
          onCreate={(trigger) => onCreate({ entry: item.entry, following, trigger })}
        />
      )}
    </li>
  );
}

function Summary({ totals: { withdrawal, contribution, unpaired_count } }: { totals: Totals }) {
  const figures = [
    ["Retiradas da empresa", withdrawal.total],
    ["Aportes na empresa", contribution.total],
    ["Com par", withdrawal.paired + contribution.paired],
    [`Sem par (${unpaired_count})`, withdrawal.unpaired + contribution.unpaired],
  ] as const;
  return (
    <dl className="flex flex-wrap gap-x-4 gap-y-3 rounded-xl border bg-card p-4 text-sm md:gap-x-8">
      {figures.map(([label, cents]) => (
        <div key={label} className="grow basis-[calc(50%-0.5rem)] md:grow-0 md:basis-auto">
          <dt className="text-muted-foreground">{label}</dt>
          <dd className="text-base font-semibold">
            <Money cents={cents} />
          </dd>
        </div>
      ))}
    </dl>
  );
}

function Views({ totals, paired, personalId }: { totals: Totals; paired: boolean; personalId: string }) {
  const { href } = useFinanceAddress();
  const views = [
    { label: `Sem par (${totals.unpaired_count})`, ver: null, isOpen: !paired },
    { label: `Pareados (${totals.paired_count})`, ver: "pareados", isOpen: paired },
  ];
  return (
    <nav aria-label="Listas da conciliação">
      <ul className="flex flex-wrap gap-2">
        {views.map(({ label, ver, isOpen }) => (
          <li key={label}>
            <Link
              href={href("/financeiro/conciliacao", { pessoal: personalId, ver })}
              scroll={false}
              aria-current={isOpen ? "page" : undefined}
              className={cn(
                "inline-flex min-h-11 items-center rounded-md px-3 text-sm text-primary underline underline-offset-4 md:min-h-9",
                isOpen && "bg-accent font-semibold text-accent-foreground no-underline",
              )}
            >
              {label}
            </Link>
          </li>
        ))}
      </ul>
    </nav>
  );
}

function NothingHere({ paired, year }: { paired: boolean; year: number }) {
  return paired ? (
    <EmptyState
      icon={ArrowLeftRight}
      title={`Nenhum par em ${year}`}
      description="Os lançamentos que você parear aparecem aqui."
    />
  ) : (
    <EmptyState
      icon={CircleCheck}
      title={`Tudo conciliado em ${year}`}
      description="Nenhuma retirada ou aporte sem par."
    />
  );
}

export function CardsSkeleton() {
  return (
    <div className="space-y-4">
      {Array.from({ length: 3 }, (_, index) => (
        <Skeleton key={index} className="h-40 w-full rounded-xl" />
      ))}
    </div>
  );
}
