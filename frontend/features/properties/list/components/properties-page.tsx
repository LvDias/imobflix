"use client";

import { cn } from "cn";
import { Building2, PackageOpen, Plus, SearchX, SlidersHorizontal } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { FormSheet } from "@/components/shared/form-sheet";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { ResultMessage } from "@/components/shared/result-message";
import { SearchField } from "@/components/shared/search-field";
import { Button } from "@/components/ui/button";
import {
  propertiesPerPage,
  useInAgency,
  useProperties,
  usePropertyPermissions,
  type Property,
} from "../../shared/api/use-properties";
import { useRemovedProperties } from "../../shared/api/use-removed";
import { PropertyAreas } from "../../shared/components/property-areas";
import { searchRefusal } from "../../shared/text";
import type { PriceRangeHandle } from "./filter-fields";
import { NewPropertyForm } from "./new-property-form";
import { AllFilters, PurposeFilter, SortChoice, StatusFilter } from "./property-filters";
import { PropertyList } from "./property-list";
import { usePropertyAddress } from "./use-property-address";

export function PropertiesPage({ lateRents }: { lateRents?: React.ReactNode }) {
  const router = useRouter();
  const address = usePropertyAddress();
  const { chosen, filters, page, refused, search, searchesOwners } = address;
  const { canManage, canWrite } = usePropertyPermissions();
  const inAgency = useInAgency();
  // Who cannot manage every property may still restore the ones they registered.
  const canRestore = (useRemovedProperties(1, 1).data?.meta.total ?? 0) > 0 || canManage;
  const [filtering, setFiltering] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const newRef = useRef<HTMLButtonElement>(null);
  const openerRef = useRef<HTMLElement>(null);
  const filtersRef = useRef<HTMLButtonElement>(null);
  const priceRef = useRef<PriceRangeHandle>(null);

  const query = useProperties({ filters, page, enabled: !refused });
  // The empty answer of the earlier filters says nothing about these.
  const awaited = query.isPlaceholderData && query.data?.meta.total === 0;
  const total = awaited ? undefined : query.data?.meta.total;
  const totalPages = Math.max(1, Math.ceil((total ?? 0) / propertiesPerPage));
  const filtered = search !== "" || chosen > 0;
  const { chegada } = address.values;
  const onlyArrived = chegada !== null && chosen === 1 && !search;
  const allChecked = "Você já conferiu todos.";
  const nothingOnMarket = total === 0 && !filtered;
  // Tells an account that has nothing from one whose properties the default filter hides.
  const everything = useProperties({ filters: { status: "all" }, page: 1, perPage: 1, enabled: nothingOnMarket });
  const hidden = nothingOnMarket ? everything.data?.meta.total : undefined;
  const failed = query.isLoadingError ? query : nothingOnMarket && everything.isLoadingError ? everything : undefined;

  function retry(failure: Pick<typeof query, "refetch">) {
    headingRef.current?.focus();
    void failure.refetch();
  }

  function openNew(event: React.MouseEvent<HTMLButtonElement>) {
    openerRef.current = event.currentTarget;
    void address.setAdding(true);
  }

  async function goToRecord({ id }: Property) {
    await address.setAdding(false);
    router.push(`/imoveis/${id}`);
  }

  return (
    <div className="space-y-6">
      <PageHeader title="Imóveis" actions={canWrite && <NewButton ref={newRef} onClick={openNew} />} />
      <PropertyAreas active="properties" lateRents={lateRents} />
      <div className="space-y-2">
        <div className="grid items-end gap-3 lg:grid-cols-[2fr_1fr_1fr_1fr]">
          <SearchField
            ref={searchRef}
            label={searchesOwners ? "Buscar por título, bairro, código ou proprietário" : "Buscar por título, bairro ou código"}
            search={search}
            onSearch={address.applySearch}
          >
            <Button ref={filtersRef} variant="outline" className="h-11 md:h-9" onClick={() => setFiltering(true)}>
              <SlidersHorizontal aria-hidden />
              {chosen > 0 ? `Filtros (${chosen})` : "Filtros"}
            </Button>
          </SearchField>
          <SortChoice address={address} />
          <div className="hidden lg:contents">
            <PurposeFilter address={address} />
            <StatusFilter address={address} />
          </div>
        </div>
        <p role="status" className="text-sm text-muted-foreground empty:sr-only">
          {refused && searchRefusal}
        </p>
      </div>
      {chegada && (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <p className="text-sm font-semibold">Imóveis que chegaram</p>
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={() => {
              void address.change({ chegada: null });
              // This button goes away.
              searchRef.current?.focus();
            }}
          >
            Ver todos os imóveis
          </Button>
        </div>
      )}
      <ResultMessage
        scope={JSON.stringify(filters)}
        text={
          total === undefined || query.isPlaceholderData || refused || filtering
            ? undefined
            : total === 0
              ? onlyArrived
                ? allChecked
                : "Nenhum imóvel encontrado."
              : `${total} ${total === 1 ? "imóvel encontrado" : "imóveis encontrados"}.`
        }
      />
      {!refused && (
        <section className="space-y-4">
          <h2 ref={headingRef} tabIndex={-1} className="sr-only">
            Lista de imóveis
          </h2>
          {failed && (
            <ErrorState
              description="Não foi possível carregar seus imóveis."
              retrying={failed.isFetching}
              onRetry={() => retry(failed)}
            />
          )}
          {query.isRefetchError && (
            <LoadFailure retrying={query.isFetching} onRetry={() => retry(query)}>
              Não foi possível atualizar seus imóveis.
            </LoadFailure>
          )}
          {(query.isPending || awaited || (nothingOnMarket && everything.isPending)) && <LoadingRows rows={10} />}
          {hidden === 0 && (
            <EmptyState
              icon={Building2}
              title="Nenhum imóvel ainda"
              description={
                inAgency
                  ? "Os imóveis da imobiliária aparecem aqui."
                  : "Cadastre os imóveis que você vende ou aluga. Depois, encontre por filtro e ligue aos seus negócios. Eles ficam só na sua conta: cadastrar não publica anúncio."
              }
              action={canWrite && <NewButton variant="outline" onClick={openNew} />}
            />
          )}
          {hidden !== undefined && hidden > 0 && (
            <EmptyState
              icon={Building2}
              title="Nenhum imóvel no mercado"
              description="Os vendidos, alugados e fora do mercado continuam guardados."
              action={
                <Button
                  variant="outline"
                  className="h-11 md:h-9"
                  onClick={() => {
                    headingRef.current?.focus();
                    void address.change({ situacao: "all" });
                  }}
                >
                  Ver todos
                </Button>
              }
            />
          )}
          {total === 0 && onlyArrived && <EmptyState icon={PackageOpen} title={allChecked} />}
          {total === 0 && filtered && !onlyArrived && (
            <EmptyState
              icon={SearchX}
              title="Nada encontrado com estes filtros"
              action={
                <Button
                  variant="outline"
                  className="h-11 md:h-9"
                  onClick={() => {
                    void address.clearAll();
                    searchRef.current?.focus();
                  }}
                >
                  Limpar filtros
                </Button>
              }
            />
          )}
          {query.data && query.data.data.length === 0 && total !== undefined && total > 0 && (
            <EmptyState
              icon={Building2}
              title="Esta página não existe"
              description="A lista tem menos páginas do que o endereço pede."
              action={
                <Button
                  variant="outline"
                  className="h-11 md:h-9"
                  onClick={() => {
                    void address.goTo(1);
                    headingRef.current?.focus();
                  }}
                >
                  Ir para a primeira página
                </Button>
              }
            />
          )}
          {query.data && total !== undefined && query.data.data.length > 0 && (
            <div
              aria-busy={query.isPlaceholderData}
              className={cn("space-y-4 transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}
            >
              <PropertyList properties={query.data.data} />
              {total > propertiesPerPage && (
                <Pagination
                  page={page}
                  totalPages={totalPages}
                  total={total}
                  onPageChange={(next) => {
                    void address.goTo(next);
                    headingRef.current?.focus();
                  }}
                />
              )}
              {!filtered && page === totalPages && (
                <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                  <p className="text-sm text-muted-foreground">
                    Os vendidos, alugados e fora do mercado não aparecem aqui.
                  </p>
                  <Button
                    variant="outline"
                    className="h-11 md:h-9"
                    onClick={() => {
                      headingRef.current?.focus();
                      void address.change({ situacao: "all" });
                    }}
                  >
                    Ver todos
                  </Button>
                </div>
              )}
            </div>
          )}
        </section>
      )}
      {canRestore && (
        <Link href="/imoveis/removidos" className="inline-flex min-h-11 items-center text-sm text-primary underline">
          Imóveis removidos
        </Link>
      )}
      <FormSheet
        title="Cadastrar imóvel"
        open={address.isAdding && canWrite}
        onOpenChange={() => void address.setAdding(false)}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const opener = openerRef.current?.isConnected ? openerRef.current : newRef.current;
          opener?.focus();
        }}
      >
        <NewPropertyForm onCreated={(property) => void goToRecord(property)} onClose={() => void address.setAdding(false)} />
      </FormSheet>
      <FormSheet
        title="Filtros"
        open={filtering}
        onOpenChange={setFiltering}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          filtersRef.current?.focus();
        }}
      >
        <AllFilters address={address} priceRef={priceRef} />
        <div className="flex flex-col gap-2">
          <Button
            className="h-11"
            onClick={() => {
              if (priceRef.current?.apply() !== false) setFiltering(false);
            }}
          >
            Ver resultados
          </Button>
          <Button
            variant="outline"
            className="h-11"
            onClick={() => {
              void address.clearChoices();
              setFiltering(false);
            }}
          >
            Limpar filtros
          </Button>
        </div>
      </FormSheet>
    </div>
  );
}

function NewButton(props: React.ComponentProps<typeof Button>) {
  return (
    <Button className="h-11 md:h-9" {...props}>
      <Plus aria-hidden />
      Cadastrar imóvel
    </Button>
  );
}
