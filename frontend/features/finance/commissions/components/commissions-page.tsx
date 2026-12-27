"use client";

import { useEffect, useRef } from "react";
import Link from "next/link";
import { BadgeDollarSign, BookLock } from "lucide-react";
import { cn } from "cn";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { EmptyState } from "@/components/shared/empty-state";
import { FormField } from "@/components/shared/form-field";
import { Pagination } from "@/components/shared/pagination";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { NativeSelect } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useBooks, type Book } from "../../shared/api/use-books";
import { useCommissionCounts } from "../../shared/api/use-counts";
import { NoBooks } from "../../shared/components/book-states";
import { Choices } from "../../shared/components/choices";
import { FinanceBlock } from "../../shared/components/finance-block";
import { FinanceHeader } from "../../shared/components/finance-header";
import { Showing } from "../../shared/components/open-book";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { commissionsPerPage, commissionsScope, isInBook, useCommissions, type CommissionView } from "../api/commissions";
import { closedAgain } from "../texts";
import { CommissionList } from "./commission-list";
import { CommissionSheet, useCommissionSheet } from "./commission-sheet";
import { PartnerForm } from "./partner-form";
import { PassingForm } from "./passing-form";
import { ReviewForm } from "./review-form";

const path = "/financeiro/comissoes";
const slugs = ["a-revisar", "pendencias", "confirmadas", "encerradas"] as const;
type Slug = (typeof slugs)[number];

const views: Record<Slug, { view: CommissionView; label: string; empty: string }> = {
  "a-revisar": { view: "to_review", label: "A revisar", empty: "Nenhuma comissão para revisar" },
  pendencias: { view: "issues", label: "Pendências", empty: "Nenhuma pendência." },
  confirmadas: { view: "confirmed", label: "Confirmadas", empty: "Nenhuma comissão confirmada." },
  encerradas: { view: "closed", label: "Encerradas", empty: "Nenhuma comissão encerrada." },
};

export function CommissionsPage() {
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
        title="Comissões"
        description="Vendas fechadas que ainda precisam entrar no financeiro."
        nav={!withoutBooks}
      />
      <FinanceBlock query={query} errorText="Não foi possível carregar os seus livros." skeleton={<CommissionsSkeleton />}>
        {(books) => {
          const companyBooks = books.filter(({ kind }) => kind === "business");
          return companyBooks.length > 0 || managesBooks ? <Commissions books={companyBooks} /> : <NoAccess />;
        }}
      </FinanceBlock>
    </div>
  );
}

function NoAccess() {
  return (
    <EmptyState
      icon={BookLock}
      title="Você precisa ter acesso a um livro da empresa para ver as comissões."
      description="Fale com o titular da conta."
    />
  );
}

function Commissions({ books }: { books: Book[] }) {
  const [address, setAddress] = useQueryStates({ ver: parseAsStringLiteral(slugs), pagina: parseAsString });
  const slug = address.ver ?? "a-revisar";
  const page = /^[1-9]\d{0,5}$/.test(address.pagina ?? "") ? Number(address.pagina) : 1;
  const { view, label, empty } = views[slug];
  const query = useCommissions(view, page);
  const pages = Math.max(1, Math.ceil((query.data?.meta.total ?? 0) / commissionsPerPage));
  const isPastEnd = query.data?.data.length === 0 && query.data.meta.total > 0 && !query.isPlaceholderData;
  useEffect(() => {
    if (isPastEnd) void setAddress({ pagina: pages === 1 ? null : String(pages) }, { history: "replace" });
  }, [isPastEnd, pages, setAddress]);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const review = useCommissionSheet();
  const dividing = useCommissionSheet();
  const passing = useCommissionSheet();
  const openPage = (next: number) => {
    void setAddress({ pagina: next === 1 ? null : String(next) }, { history: "push" });
    headingRef.current?.focus();
  };

  if (query.error instanceof ApiError && query.error.status === 403) return <NoAccess />;
  return (
    <div className="space-y-4">
      {books.length === 0 && (
        <Alert role="note">
          <AlertDescription className="gap-3 text-foreground">
            <p>
              As comissões entram num livro do tipo Empresa (PJ), mesmo que você trabalhe sem empresa aberta e receba no CPF.
              Ele separa o dinheiro do trabalho.
            </p>
            <Button asChild className="h-11 max-md:w-full md:h-9">
              <Link href="/financeiro/ajustes?secao=livros&novo=comissoes">Criar livro</Link>
            </Button>
          </AlertDescription>
        </Alert>
      )}
      <ViewPicker
        slug={slug}
        onChange={(next) => void setAddress({ ver: next, pagina: null }, { history: "push" })}
      />
      <section aria-labelledby="comissoes-lista" className="space-y-4">
        <h2 id="comissoes-lista" ref={headingRef} tabIndex={-1} className="sr-only">
          {label}
        </h2>
        {view === "to_review" && <p className="text-sm">Ficam fora de todos os totais até você confirmar.</p>}
        <FinanceBlock
          query={query}
          errorText="Não foi possível carregar as comissões."
          skeleton={<CommissionsSkeleton />}
        >
          {({ data, meta }) => {
            if (meta.total === 0) {
              return view === "to_review" ? (
                <EmptyState
                  icon={BadgeDollarSign}
                  title={empty}
                  description="Quando um negócio com honorários for fechado, a comissão aparece aqui em alguns segundos."
                />
              ) : (
                <p className="text-sm">{empty}</p>
              );
            }
            if (data.length === 0) return <CommissionsSkeleton />;
            return (
              <div className="space-y-6">
                <CommissionList
                  commissions={data}
                  caption={`${label}, página ${meta.page} de ${pages}`}
                  headingRef={headingRef}
                  onReview={books.length > 0 ? review.showFrom : undefined}
                  onPartner={dividing.showFrom}
                  onPassOn={passing.showFrom}
                />
                {pages > 1 && (
                  <Pagination page={meta.page} totalPages={pages} total={meta.total} onPageChange={openPage} />
                )}
              </div>
            );
          }}
        </FinanceBlock>
      </section>
      <Showing text={`Mostrando ${label}.`} bookId={commissionsScope} />
      {books.length > 0 && (
        <CommissionSheet sheet={review} title="Revisar comissão" headingRef={headingRef}>
          {(commission) => (
            <>
              {commission.has_other_issue && <p className="text-sm">{closedAgain}</p>}
              <ReviewForm commission={commission} books={books} headingRef={headingRef} onClose={review.close} />
            </>
          )}
        </CommissionSheet>
      )}
      <CommissionSheet sheet={dividing} title="Dividir com parceiro" headingRef={headingRef}>
        {(commission) =>
          isInBook(commission) && <PartnerForm commission={commission} headingRef={headingRef} onClose={dividing.close} />
        }
      </CommissionSheet>
      <CommissionSheet sheet={passing} title="Marcar como repassado" headingRef={headingRef}>
        {(commission) =>
          isInBook(commission) &&
          commission.partner && (
            <PassingForm
              commission={commission}
              partner={commission.partner}
              headingRef={headingRef}
              onClose={passing.close}
            />
          )
        }
      </CommissionSheet>
    </div>
  );
}

function ViewPicker({ slug, onChange }: { slug: Slug; onChange: (slug: Slug) => void }) {
  const { href } = useFinanceAddress();
  const { data: counts } = useCommissionCounts(true);
  const countOf: Partial<Record<Slug, number>> = { "a-revisar": counts?.to_review, pendencias: counts?.issues };
  const options = slugs.map((value) => ({
    value,
    label: countOf[value] === undefined ? views[value].label : `${views[value].label} (${countOf[value]})`,
  }));
  return (
    <>
      <div className="md:hidden">
        <FormField label="Mostrar">
          {(control) => (
            <NativeSelect {...control} value={slug} onChange={(event) => onChange(event.target.value as Slug)}>
              <Choices options={options} />
            </NativeSelect>
          )}
        </FormField>
      </div>
      <nav aria-label="Comissões" className="max-md:hidden">
        <ul className="flex flex-wrap gap-2">
          {options.map(({ value, label }) => (
            <li key={value}>
              <Button
                asChild
                variant="outline"
                className={cn(
                  "tabular-nums",
                  value === slug &&
                    "border border-primary bg-accent text-accent-foreground hover:bg-accent dark:border-primary dark:bg-accent dark:hover:bg-accent",
                )}
              >
                <Link href={href(path, { ver: value })} scroll={false} aria-current={value === slug ? "page" : undefined}>
                  {label}
                </Link>
              </Button>
            </li>
          ))}
        </ul>
      </nav>
    </>
  );
}

function CommissionsSkeleton() {
  return (
    <div className="space-y-3">
      {Array.from({ length: 3 }, (_, index) => (
        <Skeleton key={index} className="h-28 w-full md:h-16" />
      ))}
    </div>
  );
}
