"use client";

import { cn } from "cn";
import { Building2, Plus, SearchX, SlidersHorizontal } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import { Delayed } from "@/components/shared/delayed";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { FormSheet } from "@/components/shared/form-sheet";
import { LoadFailure } from "@/components/shared/load-failure";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { ResultMessage } from "@/components/shared/result-message";
import { SearchField } from "@/components/shared/search-field";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import type { PriceRangeHandle } from "../../list/components/filter-fields";
import { usePropertyPermissions } from "../../shared/api/use-properties";
import { PropertyAreas } from "../../shared/components/property-areas";
import {
  developmentsPerPage,
  useDevelopments,
  useRemovedDevelopments,
  type Development,
} from "../api/use-developments";
import { DevelopmentCards } from "./development-cards";
import { AllFilters, SortChoice, WorksFilter } from "./development-filters";
import { NewDevelopmentForm } from "./new-development-form";
import { useDevelopmentAddress } from "./use-development-address";

export function DevelopmentsPage({ lateRents }: { lateRents?: React.ReactNode }) {
  const router = useRouter();
  const address = useDevelopmentAddress();
  const { chosen, filters, page, refused, search, values } = address;
  const { canManage, canWrite } = usePropertyPermissions();
  // Who cannot manage every development may still restore the ones they registered.
  const canRestore = (useRemovedDevelopments(1, 1).data?.meta.total ?? 0) > 0 || canManage;
  const [filtering, setFiltering] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const newRef = useRef<HTMLButtonElement>(null);
  const openerRef = useRef<HTMLElement>(null);
  const filtersRef = useRef<HTMLButtonElement>(null);
  const priceRef = useRef<PriceRangeHandle>(null);

  const query = useDevelopments(filters, page, !refused);
  // The empty answer of the earlier filters says nothing about these.
  const awaited = query.isPlaceholderData && query.data?.meta.total === 0;
  const total = awaited ? undefined : query.data?.meta.total;
  const rows = query.data?.data ?? [];
  const filtered = search !== "" || chosen > 0;

  function retry() {
    headingRef.current?.focus();
    void query.refetch();
  }

  function openNew(event: React.MouseEvent<HTMLButtonElement>) {
    openerRef.current = event.currentTarget;
    void address.setAdding(true);
  }

  async function goToRecord({ id }: Development) {
    await address.setAdding(false);
    router.push(`/imoveis/empreendimentos/${id}`);
  }

  return (
    <div className="space-y-6">
      <PageHeader title="Imóveis" actions={canWrite && <NewButton ref={newRef} onClick={openNew} />} />
      <PropertyAreas active="developments" lateRents={lateRents} />
      <div className="space-y-2">
        <div className="grid items-end gap-3 lg:grid-cols-[2fr_1fr_1fr]">
          <SearchField
            ref={searchRef}
            label="Buscar por empreendimento ou construtora"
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
            <WorksFilter address={address} />
          </div>
        </div>
        {(values.quartos ?? values.de ?? values.ate) !== null && (
          <p className="text-sm text-muted-foreground">Quartos e preço valem para a mesma planta.</p>
        )}
        <p role="status" className="text-sm text-muted-foreground empty:sr-only">
          {refused && "Aqui não dá para buscar por CPF ou CNPJ."}
        </p>
      </div>
      <ResultMessage
        scope={JSON.stringify(filters)}
        text={
          total === undefined || query.isPlaceholderData || refused || filtering
            ? undefined
            : total === 0
              ? "Nenhum empreendimento encontrado."
              : `${total} ${total === 1 ? "empreendimento encontrado" : "empreendimentos encontrados"}.`
        }
      />
      {!refused && (
        <section className="space-y-4">
          <h2 ref={headingRef} tabIndex={-1} className="sr-only">
            Lista de empreendimentos
          </h2>
          {query.isLoadingError && (
            <ErrorState
              description="Não foi possível carregar os empreendimentos."
              retrying={query.isFetching}
              onRetry={retry}
            />
          )}
          {query.isRefetchError && (
            <LoadFailure retrying={query.isFetching} onRetry={retry}>
              Não foi possível atualizar os empreendimentos.
            </LoadFailure>
          )}
          {(query.isPending || awaited) && <LoadingCards />}
          {total === 0 && !filtered && (
            <EmptyState
              icon={Building2}
              title="Nenhum empreendimento ainda"
              description="Cadastre os lançamentos que você vende, com as plantas e a tabela de preços. Depois, crie o negócio sem digitar tudo de novo."
              action={canWrite && <NewButton variant="outline" onClick={openNew} />}
            />
          )}
          {total === 0 && filtered && (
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
          {total !== undefined && total > 0 && rows.length === 0 && (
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
          {total !== undefined && rows.length > 0 && (
            <div
              aria-busy={query.isPlaceholderData}
              className={cn("space-y-4 transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}
            >
              <DevelopmentCards developments={rows} />
              {total > developmentsPerPage && (
                <Pagination
                  page={page}
                  totalPages={Math.ceil(total / developmentsPerPage)}
                  total={total}
                  onPageChange={(next) => {
                    void address.goTo(next);
                    headingRef.current?.focus();
                  }}
                />
              )}
            </div>
          )}
        </section>
      )}
      {canRestore && (
        <Link
          href="/imoveis/empreendimentos/removidos"
          className="inline-flex min-h-11 items-center text-sm text-primary underline"
        >
          Empreendimentos removidos
        </Link>
      )}
      <FormSheet
        title="Cadastrar empreendimento"
        open={address.isAdding && canWrite}
        onOpenChange={() => void address.setAdding(false)}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const opener = openerRef.current?.isConnected ? openerRef.current : newRef.current;
          opener?.focus();
        }}
      >
        <NewDevelopmentForm
          onCreated={(development) => void goToRecord(development)}
          onClose={() => void address.setAdding(false)}
        />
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

function LoadingCards() {
  return (
    <Delayed>
      <div aria-busy="true" className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
        <span className="sr-only">Carregando…</span>
        {Array.from({ length: 6 }, (_, index) => (
          <Skeleton key={index} className="h-72 rounded-xl" />
        ))}
      </div>
    </Delayed>
  );
}

function NewButton(props: React.ComponentProps<typeof Button>) {
  return (
    <Button className="h-11 md:h-9" {...props}>
      <Plus aria-hidden />
      Cadastrar empreendimento
    </Button>
  );
}
