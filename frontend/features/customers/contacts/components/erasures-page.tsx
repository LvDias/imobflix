"use client";

import { CalendarClock } from "lucide-react";
import Link from "next/link";
import { parseAsInteger, useQueryStates } from "nuqs";
import { useEffect } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { erasuresPerPage, useErasures, type ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { useReadsInAgency } from "@/features/customers/shared/api/use-ownership";
import { erasedItem, erasureHeadingId } from "@/features/customers/shared/components/erasure-status";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import { parseAsOption } from "@/features/customers/shared/components/option-parser";
import { ApiError } from "@/lib/api/client";
import { ClosingQuestion, ItemsQuestion } from "./closing-question";
import { ErasureActions, ErasureDetails, erasureIcons, type ActOnErasure } from "./erasure-request";
import { ErasureSheet, useErasureSheet } from "./erasure-sheets";
import { BackToCustomers, RequestsAndNotices } from "./requests-and-notices";

const situations = {
  open: "Em aberto",
  applied: "Dados apagados",
  cancelled: "Cancelados",
  fallen: "Encerrados sem documento",
  all: "Todos",
};
const address = {
  situacao: parseAsOption(situations).withDefault("open"),
  pagina: parseAsInteger.withDefault(1),
};

const focusTitle = () => document.querySelector("h1")?.focus();

export function ErasuresPage() {
  const [{ situacao, pagina }, setAddress] = useQueryStates(address);
  const page = Math.max(1, pagina);
  const query = useErasures({ status: situacao === "all" ? undefined : situacao }, page);
  const forbidden = !useReadsInAgency() || (query.error instanceof ApiError && query.error.status === 403);
  const total = query.data?.meta.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / erasuresPerPage));
  const rows = query.data?.data ?? [];
  const sheet = useErasureSheet();
  const isPastTheEnd = query.isSuccess && !query.isFetching && page > totalPages;

  useEffect(() => {
    if (isPastTheEnd) void setAddress({ pagina: totalPages === 1 ? null : totalPages });
  }, [isPastTheEnd, setAddress, totalPages]);

  function retry() {
    focusTitle();
    void query.refetch();
  }

  return (
    <div className="space-y-6">
      <PageHeader
        title="Pedidos para apagar dados"
        description={
          forbidden
            ? undefined
            : "Pedidos feitos em nome do cliente. Nada é apagado antes do prazo de cada um."
        }
        before={<BackToCustomers />}
      />
      {forbidden ? (
        <ErrorState {...pageForbidden} />
      ) : (
        <>
          <RequestsAndNotices active="erasures" />
          <div className="space-y-2 md:max-w-60">
            <FormField label="Situação">
              {(control) => (
                <NativeSelect
                  {...control}
                  value={address.situacao.serialize(situacao)}
                  onChange={(event) =>
                    void setAddress({ situacao: address.situacao.parse(event.target.value), pagina: null })
                  }
                >
                  {Object.entries(situations).map(([value, label]) => (
                    <NativeSelectOption key={value} value={address.situacao.serialize(value as keyof typeof situations)}>
                      {label}
                    </NativeSelectOption>
                  ))}
                </NativeSelect>
              )}
            </FormField>
            <p role="status" className="text-sm text-muted-foreground empty:sr-only">
              {query.isSuccess && total > 0 && `${total} ${total === 1 ? "pedido" : "pedidos"}`}
            </p>
          </div>
          {query.isPending && <LoadingRows rows={6} />}
          {query.isLoadingError && (
            <ErrorState
              description="Não foi possível carregar os pedidos."
              retrying={query.isFetching}
              onRetry={retry}
            />
          )}
          {query.isRefetchError && (
            <LoadFailure retrying={query.isFetching} onRetry={retry}>
              Não foi possível atualizar os pedidos.
            </LoadFailure>
          )}
          {query.isSuccess && total === 0 && !query.isFetching && (
            <NoRequests
              situation={situacao}
              onShowAll={() => {
                void setAddress({ situacao: "all", pagina: null });
                focusTitle();
              }}
            />
          )}
          <ErasureSheet {...sheet} rows={rows} />
          {rows.length > 0 && (
            <div className="space-y-4">
              <Card className="py-0">
                <ul className="divide-y">
                  {rows.map((request) => (
                    <Item key={request.id} request={request} onAct={sheet.show} />
                  ))}
                </ul>
              </Card>
              {total > erasuresPerPage && (
                <Pagination
                  page={page}
                  totalPages={totalPages}
                  total={total}
                  onPageChange={(next) => {
                    void setAddress({ pagina: next === 1 ? null : next }, { history: "push" });
                    focusTitle();
                  }}
                />
              )}
              {/* Last: it may arrive late, and must not move what is being pressed. */}
              <MemberNamesFailure focusTitle={focusTitle} />
            </div>
          )}
        </>
      )}
    </div>
  );
}

function NoRequests({ situation, onShowAll }: { situation: keyof typeof situations; onShowAll: () => void }) {
  if (situation === "all") {
    return (
      <EmptyState
        icon={CalendarClock}
        title="Nenhum pedido ainda"
        action={
          <Button asChild variant="outline" className="h-11 md:h-9">
            <Link href="/clientes">Ver clientes</Link>
          </Button>
        }
      />
    );
  }
  return (
    <EmptyState
      icon={CalendarClock}
      title={situation === "open" ? "Nenhum pedido em aberto" : "Nenhum pedido nesta situação"}
      description={
        situation === "open"
          ? "Quando a imobiliária pedir para apagar dados de um cliente trazido por um corretor, o pedido aparece aqui."
          : undefined
      }
      action={
        <Button variant="outline" className="h-11 md:h-9" onClick={onShowAll}>
          Ver todos os pedidos
        </Button>
      }
    />
  );
}

function Item({ request, onAct }: { request: ErasureRequest; onAct: ActOnErasure }) {
  const Icon = erasureIcons[request.status];
  return (
    <li className="flex flex-col gap-4 p-4 text-sm lg:flex-row lg:justify-between">
      <div className="min-w-0 space-y-2">
        <h2 id={erasureHeadingId(request.id)} tabIndex={-1} className="flex items-start gap-2 text-base font-semibold wrap-anywhere">
          <Icon className="mt-1 size-4 shrink-0" aria-hidden />
          Apagar {erasedItem(request)}
        </h2>
        <Customer request={request} />
        <ErasureDetails request={request} />
        <ClosingQuestion request={request} onAct={onAct} />
        <ItemsQuestion request={request} onAct={onAct} />
      </div>
      <div className="flex shrink-0 flex-col gap-2 empty:hidden md:flex-row md:items-start">
        <ErasureActions request={request} onAct={onAct} />
      </div>
    </li>
  );
}

function Customer({ request: { status, contact_id, contact_name, is_contact_removed, is_only_agency_copy, can_contest, block, document_id } }: { request: ErasureRequest }) {
  // Who left has no page here.
  if (contact_name && (is_contact_removed || is_only_agency_copy)) return <p className="wrap-anywhere">{contact_name}</p>;
  if (contact_name) {
    return (
      <Link
        href={`/clientes/${contact_id}`}
        className="inline-flex min-h-11 items-center text-primary underline wrap-anywhere md:min-h-0"
      >
        {contact_name}
      </Link>
    );
  }
  // Nothing is left of who was erased.
  if (status === "applied" && !block && !document_id) return null;
  return (
    <p className="text-muted-foreground">
      {can_contest
        ? "Você não atende mais este cliente, mas foi quem trouxe. Ainda pode contestar."
        : is_only_agency_copy
          ? "Cliente que saiu da imobiliária"
          : "Cliente que você não atende mais"}
    </p>
  );
}
