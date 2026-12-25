"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import { useQueryClient } from "@tanstack/react-query";
import { Scale } from "lucide-react";
import { parseAsStringLiteral, useQueryState } from "nuqs";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { useOwnAddress } from "@/components/shared/use-own-address";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCurrentUser } from "@/lib/session";
import { financeKey, useBooks, type Book } from "../../shared/api/use-books";
import { BookPicker } from "../../shared/components/book-picker";
import { BookNotFound, NoBooks } from "../../shared/components/book-states";
import { BlockSkeleton } from "../../shared/components/finance-block";
import { FinanceHeader } from "../../shared/components/finance-header";
import { BookContent, Showing, useForgottenBooks } from "../../shared/components/open-book";
import { PeriodPicker } from "../../shared/components/period-picker";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { useLostText } from "../../shared/components/use-lost-text";
import { readPeriod } from "../../shared/periods";
import { CardsSkeleton, ReconciliationList } from "./reconciliation-list";

function choose(books: Book[], livro: string | null, pessoal: string | null) {
  const companies = books.filter(({ kind }) => kind === "business");
  const personals = books.filter(({ kind }) => kind === "personal");
  const asked = books.find(({ id }) => id === livro);
  const askedPersonal = asked?.kind === "personal" ? asked : undefined;
  return {
    companies,
    personals,
    company: livro === null || askedPersonal ? companies.at(0) : asked,
    personal: pessoal === null ? (askedPersonal ?? personals.at(0)) : personals.find(({ id }) => id === pessoal),
  };
}

export function ReconciliationPage() {
  const query = useBooks();
  const client = useQueryClient();
  const { livro, pessoal, ano, setAddress } = useFinanceAddress();
  const ver = useOwnAddress(useQueryState("ver", parseAsStringLiteral(["pareados"]))[0]);
  const [lost, setLost] = useState<string>();
  const contentRef = useRef<HTMLDivElement>(null);
  const { period, yearValid } = readPeriod("year", ano, null);
  const { companies, personals, company, personal } = choose(query.data ?? [], livro, pessoal);
  const paired = ver === "pareados";

  const bothIds = company && personal && `${company.id} ${personal.id}`;
  const shownIds = bothIds === lost ? undefined : bothIds;
  useLostText(shownIds, Boolean(shownIds));
  useForgottenBooks(shownIds);
  const companyToOpen = company?.id === livro ? undefined : company?.id;
  const personalToOpen = personal?.id === pessoal ? undefined : personal?.id;
  useEffect(() => {
    if (!bothIds || (!companyToOpen && !personalToOpen && yearValid)) return;
    void setAddress(
      {
        ...(companyToOpen && { livro: companyToOpen }),
        ...(personalToOpen && { pessoal: personalToOpen }),
        ...(!yearValid && { ano: null }),
      },
      { history: "replace" },
    );
  }, [bothIds, companyToOpen, personalToOpen, yearValid, setAddress]);

  if (query.data?.length === 0) {
    return (
      <div className="space-y-6">
        <FinanceHeader title="Financeiro" nav={false} />
        <NoBooks />
      </div>
    );
  }
  const needsBook = query.data && (companies.length === 0 || personals.length === 0);
  const isOpen = company && personal && bothIds !== lost;
  const notFound = query.data && !needsBook && !isOpen;
  const openBook = (book: { livro: string } | { pessoal: string }) =>
    void setAddress({ ...book, pagina: null }, { history: "push" });

  return (
    <div className="space-y-6">
      <FinanceHeader
        title="Conciliação"
        description="Cada retirada ou aporte da empresa deve ter o outro lado no livro pessoal."
        nav={!notFound}
        pickers={
          isOpen && (
            <>
              <div className="md:max-w-80 md:min-w-0 md:flex-1">
                <BookPicker
                  label="Livro da empresa"
                  withKind={false}
                  books={companies}
                  book={company}
                  onChange={(id) => openBook({ livro: id })}
                />
              </div>
              <div className="md:max-w-80 md:min-w-0 md:flex-1">
                <BookPicker
                  label="Livro pessoal"
                  withKind={false}
                  books={personals}
                  book={personal}
                  onChange={(id) => openBook({ pessoal: id })}
                />
              </div>
              <div className="md:ml-auto md:shrink-0">
                <PeriodPicker kind="year" period={period} />
              </div>
            </>
          )
        }
      />
      <div ref={contentRef} tabIndex={-1} aria-busy={query.isPending}>
        {query.isPending && (
          <BlockSkeleton>
            <div className="space-y-6">
              <Skeleton className="h-11 w-full md:h-9" />
              <CardsSkeleton />
            </div>
          </BlockSkeleton>
        )}
        {query.isLoadingError && (
          <ErrorState
            description="Não foi possível carregar os seus livros."
            onRetry={() => {
              contentRef.current?.focus();
              void query.refetch();
            }}
          />
        )}
        {needsBook && <NeedsBook missing={personals.length === 0 ? "pessoal" : "da empresa"} />}
        {notFound && (
          <BookNotFound
            onLeave={() => {
              for (const id of lost?.split(" ") ?? []) client.removeQueries({ queryKey: financeKey(id) });
              setLost(undefined);
            }}
          />
        )}
        {isOpen && (
          <BookContent key={bothIds} bookId={`${company.id} ${personal.id}`} onLost={setLost}>
            <ReconciliationList
              company={company}
              personal={personal}
              year={period.year}
              paired={paired}
              contentRef={contentRef}
            />
          </BookContent>
        )}
      </div>
      {isOpen && (
        <Showing
          text={`Mostrando ${paired ? "os pareados" : "o que está sem par"} de ${period.year}, livros ${company.name} e ${personal.name}.`}
          bookId={company.id}
        />
      )}
    </div>
  );
}

function NeedsBook({ missing }: { missing: string }) {
  const { data: user } = useCurrentUser();
  const createsBooks = user?.workspace?.permissions.includes("finance:manage");
  return (
    <EmptyState
      icon={Scale}
      title="Faltam livros para conciliar"
      description="Para conciliar, você precisa ter acesso a um livro da empresa e a um pessoal."
      action={
        createsBooks && (
          <Button asChild className="h-11 md:h-9">
            <Link href="/financeiro/ajustes?secao=livros&novo=1">Criar livro {missing}</Link>
          </Button>
        )
      }
    />
  );
}
