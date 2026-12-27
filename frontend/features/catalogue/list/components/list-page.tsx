"use client";

import { cn } from "cn";
import { Building2, SearchX, SlidersHorizontal } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { Delayed } from "@/components/shared/delayed";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { FormSheet } from "@/components/shared/form-sheet";
import { LoadFailure } from "@/components/shared/load-failure";
import { Pagination } from "@/components/shared/pagination";
import { ResultMessage } from "@/components/shared/result-message";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCatalogueAccess } from "../../shared/api/use-catalogue";
import { LimitMessage } from "../../shared/components/limit-message";
import { isLimit } from "../../shared/text";
import { offersPerPage, useOffers } from "../api/use-offers";
import { useCatalogueAddress, type CatalogueAddress } from "../use-catalogue-address";
import { AllFilters, CategoryField, CityField, CountField, PriceFilter, SortField } from "./filter-fields";
import { OfferCard } from "./offer-card";

const cards = "grid gap-4 md:grid-cols-2 xl:grid-cols-3";

function LoadingCards() {
  return (
    <Delayed>
      <div aria-busy="true" className={cards}>
        <span className="sr-only">Carregando…</span>
        {Array.from({ length: 6 }, (_, card) => (
          <Skeleton key={card} className="h-80 w-full rounded-xl" />
        ))}
      </div>
    </Delayed>
  );
}

function countText({ has_more, total }: { has_more: boolean; total: number }) {
  if (has_more) return `Mais de ${total} imóveis encontrados.`;
  if (total === 0) return "Nenhum imóvel encontrado.";
  return `${total} ${total === 1 ? "imóvel encontrado" : "imóveis encontrados"}.`;
}

export function ListPage() {
  const address = useCatalogueAddress();
  const { canWrite } = useCatalogueAccess();
  const { cities, isListed, options, page, query } = address;
  const offers = useOffers(query);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const isEmpty = cities.data?.cities.length === 0;
  const failed = [cities, offers].find((reading) => reading.isLoadingError);
  const result = query ? offers.data : undefined;

  function content() {
    if (failed) {
      const retry = {
        retrying: failed.isFetching,
        onRetry: () => {
          headingRef.current?.focus();
          void failed.refetch();
        },
      };
      if (isLimit(failed.error)) return <LimitMessage error={failed.error} of="list" {...retry} />;
      return <ErrorState description="Não foi possível carregar o catálogo." {...retry} />;
    }
    if (isEmpty) {
      return (
        <EmptyState
          icon={Building2}
          title="O catálogo ainda está vazio"
          description="Seja o primeiro a oferecer um imóvel a outros corretores."
          action={
            canWrite && (
              <Button asChild variant="outline" className="h-11 md:h-9">
                <Link href="/imoveis/catalogo/meus">Pôr um imóvel</Link>
              </Button>
            )
          }
        />
      );
    }
    if (cities.data && address.city && !isListed) return <NothingInCity name={address.city.name} />;
    if (!result) return <LoadingCards />;
    return <Results address={address} result={result} isOld={offers.isPlaceholderData} headingRef={headingRef} />;
  }

  return (
    <div className="space-y-6">
      <p className="text-sm text-muted-foreground">Imóveis à venda que outros corretores oferecem.</p>
      {cities.data && !isEmpty && <FilterBar address={address} headingRef={headingRef} />}
      {options.isLoadingError && (
        <LoadFailure retrying={options.isFetching} onRetry={() => void options.refetch()}>
          Não foi possível carregar os tipos e os bairros.
        </LoadFailure>
      )}
      <ResultMessage
        scope={JSON.stringify({ ...query, page: undefined })}
        text={result && !offers.isPlaceholderData ? countText(result.meta) : undefined}
      />
      <section className="space-y-4">
        <h3 ref={headingRef} tabIndex={-1} className="sr-only">
          Imóveis encontrados
        </h3>
        {content()}
        {result && page === Math.ceil(result.meta.total / offersPerPage) && result.meta.has_more && (
          <p className="text-sm text-muted-foreground">
            Mostramos até {result.meta.total} imóveis por busca. Use os filtros para chegar aos outros.
          </p>
        )}
      </section>
    </div>
  );
}

const NothingInCity = ({ name }: { name: string }) => <EmptyState icon={SearchX} title={`Nada em ${name} agora.`} />;

type HeadingRef = React.RefObject<HTMLHeadingElement | null>;

function FilterBar({ address, headingRef }: { address: CatalogueAddress; headingRef: HeadingRef }) {
  const { change, chosen, filters } = address;
  const [isOpen, setOpen] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);
  return (
    <div className="space-y-3">
      <div className="grid items-start gap-3 md:grid-cols-2 lg:grid-cols-3 2xl:grid-cols-6">
        <CityField address={address} />
        <div className="hidden lg:contents">
          <CategoryField address={address} value={filters.tipo} onChange={(next) => void change(next)} />
          <PriceFilter filters={filters} change={(next) => void change(next)} />
          <CountField label="Quartos" value={filters.quartos} onChange={(quartos) => void change({ quartos })} />
        </div>
        <SortField address={address} />
      </div>
      <Button ref={buttonRef} variant="outline" className="h-11 md:h-9" onClick={() => setOpen(true)}>
        <SlidersHorizontal aria-hidden />
        {chosen > 0 ? `Filtros (${chosen})` : "Filtros"}
      </Button>
      <FormSheet
        title="Filtros"
        open={isOpen}
        onOpenChange={setOpen}
        returnsToChoice
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          (buttonRef.current ?? headingRef.current)?.focus();
        }}
      >
        <AllFilters address={address} onDone={() => setOpen(false)} />
      </FormSheet>
    </div>
  );
}

function Results({
  address,
  result,
  isOld,
  headingRef,
}: {
  address: CatalogueAddress;
  result: NonNullable<ReturnType<typeof useOffers>["data"]>;
  isOld: boolean;
  headingRef: HeadingRef;
}) {
  const { chosen, city, clear, goTo, page } = address;
  const { data, meta } = result;
  const { total } = meta;
  // The empty answer of the earlier filters says nothing about these.
  if (total === 0 && isOld) return <LoadingCards />;
  if (total === 0 && chosen === 0 && city) return <NothingInCity name={city.name} />;
  const act = (move: () => Promise<unknown>) => {
    void move();
    headingRef.current?.focus();
  };
  if (total === 0) {
    return (
      <EmptyState
        icon={SearchX}
        title="Nada encontrado com estes filtros"
        action={
          <Button variant="outline" className="h-11 md:h-9" onClick={() => act(clear)}>
            Limpar filtros
          </Button>
        }
      />
    );
  }
  if (data.length === 0) {
    return (
      <EmptyState
        icon={Building2}
        title="Esta página não existe"
        description="A lista tem menos páginas do que o endereço pede."
        action={
          <Button variant="outline" className="h-11 md:h-9" onClick={() => act(() => goTo(1))}>
            Ir para a primeira página
          </Button>
        }
      />
    );
  }
  return (
    <div aria-busy={isOld} className={cn("space-y-4 transition-opacity duration-150", isOld && "opacity-60")}>
      <ul className={cards}>
        {data.map((offer) => (
          <li key={offer.id}>
            <OfferCard offer={offer} />
          </li>
        ))}
      </ul>
      {total > offersPerPage && (
        <Pagination
          page={page}
          totalPages={Math.ceil(total / offersPerPage)}
          total={total}
          onPageChange={(next) => act(() => goTo(next))}
        />
      )}
    </div>
  );
}
