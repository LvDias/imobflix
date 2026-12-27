"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import { BookLock, KeyRound } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { EmptyState } from "@/components/shared/empty-state";
import { FormField } from "@/components/shared/form-field";
import { FormSheet } from "@/components/shared/form-sheet";
import { Pagination } from "@/components/shared/pagination";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { NativeSelect } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useBooks, type Book } from "../../shared/api/use-books";
import { useRentalFeeCounts } from "../../shared/api/use-counts";
import { NoBooks } from "../../shared/components/book-states";
import { Choices } from "../../shared/components/choices";
import { FinanceBlock } from "../../shared/components/finance-block";
import { FinanceHeader } from "../../shared/components/finance-header";
import { Showing } from "../../shared/components/open-book";
import { focusHeadingIfLost } from "../../shared/components/record-sheet";
import { rentalFeesPerPage, rentalFeesScope, useRentalFees, type RentalFee, type RentalFeeView } from "../api/rental-fees";
import { feePlace, feeTitle } from "../texts";
import { ConfirmForm } from "./confirm-form";
import { FeeList } from "./fee-list";

const slugs = ["a-revisar", "pendencias", "confirmadas", "descartadas"] as const;
type Slug = (typeof slugs)[number];

const views: Record<Slug, { view: RentalFeeView; label: string; empty: string }> = {
  "a-revisar": { view: "to_review", label: "A revisar", empty: "Nenhuma taxa para revisar" },
  pendencias: { view: "issues", label: "Pendências", empty: "Nenhuma pendência." },
  confirmadas: { view: "confirmed", label: "Confirmadas", empty: "Nenhuma taxa confirmada." },
  descartadas: { view: "discarded", label: "Descartadas", empty: "Nenhuma taxa descartada." },
};

export function RentalFeesPage() {
  const query = useBooks();
  const { data: user } = useCurrentUser();
  const managesBooks = user?.workspace?.permissions.includes("finance:manage") ?? false;
  const withoutBooks = query.data?.length === 0;

  if (withoutBooks && !managesBooks) {
    return (
      <div className="space-y-6">
        <FinanceHeader title="Financeiro" nav={false} />
        <NoBooks />
      </div>
    );
  }
  return (
    <div className="space-y-6">
      <FinanceHeader
        title="Taxas de aluguel"
        description="A sua taxa e a comissão das locações que você administra."
        nav={!withoutBooks}
      />
      <FinanceBlock query={query} errorText="Não foi possível carregar os seus livros." skeleton={<FeesSkeleton />}>
        {(books) => {
          const companyBooks = books.filter(({ kind }) => kind === "business");
          return companyBooks.length > 0 || managesBooks ? <Fees books={companyBooks} /> : <NoAccess />;
        }}
      </FinanceBlock>
    </div>
  );
}

function NoAccess() {
  return (
    <EmptyState
      icon={BookLock}
      title="Você precisa ter acesso a um livro da empresa para ver as taxas."
      description="Fale com o titular da conta."
    />
  );
}

function Fees({ books }: { books: Book[] }) {
  const [address, setAddress] = useQueryStates({ ver: parseAsStringLiteral(slugs), pagina: parseAsString });
  const slug = address.ver ?? "a-revisar";
  const page = /^[1-9]\d{0,5}$/.test(address.pagina ?? "") ? Number(address.pagina) : 1;
  const { view, label, empty } = views[slug];
  const query = useRentalFees(view, page);
  const pages = Math.max(1, Math.ceil((query.data?.meta.total ?? 0) / rentalFeesPerPage));
  const isPastEnd = query.data?.data.length === 0 && query.data.meta.total > 0 && !query.isPlaceholderData;
  useEffect(() => {
    if (isPastEnd) void setAddress({ pagina: pages === 1 ? null : String(pages) }, { history: "replace" });
  }, [isPastEnd, pages, setAddress]);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const triggerRef = useRef<HTMLElement>(null);
  // Each opening starts the form again.
  const [{ fee, opening }, setShown] = useState<{ fee?: RentalFee; opening: number }>({ opening: 0 });
  const [open, setOpen] = useState(false);

  if (query.error instanceof ApiError && query.error.status === 403) return <NoAccess />;
  return (
    <div className="space-y-4">
      {books.length === 0 && (
        <Alert role="note">
          <AlertDescription className="gap-3 text-foreground">
            <p>As taxas entram num livro do tipo Empresa (PJ).</p>
            <Button asChild className="h-11 max-md:w-full md:h-9">
              <Link href="/financeiro/ajustes?secao=livros&novo=taxas-de-aluguel">Criar livro</Link>
            </Button>
          </AlertDescription>
        </Alert>
      )}
      <ViewPicker slug={slug} onChange={(next) => void setAddress({ ver: next, pagina: null }, { history: "push" })} />
      <section aria-labelledby="taxas-lista" className="space-y-4">
        <h2 id="taxas-lista" ref={headingRef} tabIndex={-1} className="sr-only">
          {label}
        </h2>
        {view === "to_review" && (
          <p className="text-sm">
            Ficam fora de todos os totais até você confirmar. O aluguel, que é do proprietário, nunca aparece aqui.
          </p>
        )}
        <FinanceBlock query={query} errorText="Não foi possível carregar as taxas." skeleton={<FeesSkeleton />}>
          {({ data, meta }) => {
            if (meta.total === 0) {
              return view === "to_review" ? (
                <EmptyState
                  icon={KeyRound}
                  title={empty}
                  description="Quando você registrar um recebimento de aluguel, a sua taxa aparece aqui em alguns segundos."
                />
              ) : (
                <p className="text-sm">{empty}</p>
              );
            }
            if (data.length === 0) return <FeesSkeleton />;
            return (
              <div className="space-y-6">
                <FeeList
                  fees={data}
                  headingRef={headingRef}
                  onConfirm={
                    books.length > 0
                      ? (trigger, next) => {
                          triggerRef.current = trigger;
                          setShown((last) => ({ fee: next, opening: last.opening + 1 }));
                          setOpen(true);
                        }
                      : undefined
                  }
                />
                {pages > 1 && (
                  <Pagination
                    page={meta.page}
                    totalPages={pages}
                    total={meta.total}
                    onPageChange={(next) => {
                      void setAddress({ pagina: next === 1 ? null : String(next) }, { history: "push" });
                      headingRef.current?.focus();
                    }}
                  />
                )}
              </div>
            );
          }}
        </FinanceBlock>
      </section>
      <Showing text={`Mostrando ${label}.`} bookId={rentalFeesScope} />
      {books.length > 0 && fee && (
        <FormSheet
          title="Confirmar taxa"
          description={`${feeTitle(fee)}, ${feePlace(fee)}`}
          open={open}
          startsAtTitle
          onOpenChange={(next) => !next && setOpen(false)}
          onCloseAutoFocus={() => {
            if (triggerRef.current?.isConnected) triggerRef.current.focus();
            focusHeadingIfLost(headingRef);
          }}
        >
          <ConfirmForm key={opening} fee={fee} books={books} headingRef={headingRef} onClose={() => setOpen(false)} />
        </FormSheet>
      )}
    </div>
  );
}

function ViewPicker({ slug, onChange }: { slug: Slug; onChange: (slug: Slug) => void }) {
  const { data: counts } = useRentalFeeCounts(true);
  const countOf: Partial<Record<Slug, number>> = { "a-revisar": counts?.to_review, pendencias: counts?.issues };
  return (
    <div className="md:max-w-xs">
      <FormField label="Mostrar">
        {(control) => (
          <NativeSelect {...control} value={slug} onChange={(event) => onChange(event.target.value as Slug)}>
            <Choices
              options={slugs.map((value) => ({
                value,
                label: countOf[value] === undefined ? views[value].label : `${views[value].label} (${countOf[value]})`,
              }))}
            />
          </NativeSelect>
        )}
      </FormField>
    </div>
  );
}

function FeesSkeleton() {
  return (
    <div className="space-y-3">
      {Array.from({ length: 3 }, (_, index) => (
        <Skeleton key={index} className="h-28 w-full" />
      ))}
    </div>
  );
}
