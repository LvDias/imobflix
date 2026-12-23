"use client";

import { ArrowLeft, ArrowLeftRight, CircleAlert } from "lucide-react";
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
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import {
  requestsPerPage,
  useOwnershipRequests,
  type OwnershipRequest,
} from "@/features/customers/shared/api/use-ownership-requests";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { MemberName, MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import { parseAsOption } from "@/features/customers/shared/components/option-parser";
import { ApiError } from "@/lib/api/client";
import { useMediaQuery } from "@/lib/use-media-query";

const situations = {
  open: "Em aberto",
  accepted: "Aceitos",
  refused: "Recusados",
  cancelled: "Cancelados",
  all: "Todos",
};
const address = {
  situacao: parseAsOption(situations).withDefault("open"),
  pagina: parseAsInteger.withDefault(1),
};

const focusTitle = () => document.querySelector("h1")?.focus();
const day = (instant: string) => formatDay(localDateTime(instant).date);

export function RequestsPage() {
  const [{ situacao, pagina }, setAddress] = useQueryStates(address);
  const inAgency = useIsInAgency();
  const page = Math.max(1, pagina);
  const query = useOwnershipRequests(situacao === "all" ? undefined : situacao, page, inAgency);
  const wide = useMediaQuery("(min-width: 1024px)");
  const forbidden = !inAgency || (query.error instanceof ApiError && query.error.status === 403);
  const total = query.data?.meta.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / requestsPerPage));
  const rows = query.data?.data ?? [];
  const isPastTheEnd = query.isSuccess && !query.isFetching && page > totalPages;

  useEffect(() => {
    if (isPastTheEnd) void setAddress({ pagina: totalPages === 1 ? null : totalPages });
  }, [isPastTheEnd, setAddress, totalPages]);

  function retry() {
    focusTitle();
    void query.refetch();
  }

  const Rows = wide ? RequestTable : RequestList;
  return (
    <div className="space-y-6">
      <PageHeader
        title="Pedidos sobre quem trouxe"
        description={forbidden ? undefined : "Pedidos para mudar quem trouxe um cliente."}
        before={
          <Link
            href="/clientes"
            className="inline-flex h-11 items-center gap-1 rounded-md text-sm text-primary underline md:h-auto"
          >
            <ArrowLeft className="size-4" aria-hidden />
            Clientes
          </Link>
        }
      />
      {forbidden ? (
        <ErrorState {...pageForbidden} />
      ) : (
        <>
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
          {rows.length > 0 && (
            <div className="space-y-4">
              <MemberNamesFailure focusTitle={focusTitle} />
              <Rows rows={rows} />
              {total > requestsPerPage && (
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
        icon={ArrowLeftRight}
        title="Nenhum pedido ainda"
        description="Para pedir, abra a ficha do cliente e use “Pedir mudança”, em Atendimento."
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
      icon={ArrowLeftRight}
      title={situation === "open" ? "Nenhum pedido em aberto" : "Nenhum pedido nesta situação"}
      description={
        situation === "open"
          ? "Quando alguém pedir para mudar quem trouxe um cliente, o pedido aparece aqui."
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

type RowProps = { row: OwnershipRequest };
const recordPath = (row: OwnershipRequest) => `/clientes/${row.contact_id}#atendimento`;

function Customer({ row }: RowProps) {
  if (!row.contact_name) return <span className="text-muted-foreground">Cliente que você não atende mais</span>;
  return (
    <Link href={recordPath(row)} className="font-semibold text-primary underline wrap-anywhere">
      {row.contact_name}
    </Link>
  );
}

function Change({ row }: RowProps) {
  if (row.to === "broker") return <>Da imobiliária para <MemberName id={row.broker_id} /></>;
  return <>De <MemberName id={row.broker_id} /> para a imobiliária</>;
}

function Asked({ row }: RowProps) {
  return <><MemberName id={row.requested_by_id} /> pediu em {day(row.created_at)}</>;
}

function Reason({ row }: RowProps) {
  if (!row.reason) return null;
  return <p className="text-sm whitespace-pre-wrap wrap-anywhere">Motivo: {row.reason}</p>;
}

const endings = { accepted: "Aceito", refused: "Recusado", cancelled: "Cancelado" };

function Situation({ row }: RowProps) {
  if (row.status === "open") {
    if (row.can_answer) {
      return (
        <span className="flex items-center gap-1 font-semibold text-warning">
          <CircleAlert className="size-4 shrink-0" aria-hidden />
          Esperando a sua resposta
        </span>
      );
    }
    if (row.requested_by_id === row.broker_id) return "Esperando outro administrador ou o titular";
    return <>Esperando <MemberName id={row.broker_id} /></>;
  }
  return (
    <>
      {endings[row.status]} {row.answered_by_id ? <>por <MemberName id={row.answered_by_id} /></> : "pelo sistema"}
      {row.answered_at && ` em ${day(row.answered_at)}`}
    </>
  );
}

function AnswerLink({ row }: RowProps) {
  if (!row.can_answer) return null;
  return (
    <Button asChild className="h-11 w-full md:h-9 lg:w-auto">
      <Link href={recordPath(row)} aria-label={`Responder ao pedido de ${row.contact_name}`}>
        Responder
      </Link>
    </Button>
  );
}

function RequestList({ rows }: { rows: OwnershipRequest[] }) {
  return (
    <ul className="space-y-3">
      {rows.map((row) => (
        <li key={row.id}>
          <Card className="gap-3 p-4">
            <Customer row={row} />
            <p className="text-sm wrap-anywhere"><Change row={row} /></p>
            <p className="text-sm wrap-anywhere"><Asked row={row} /></p>
            <Reason row={row} />
            <div className="text-sm wrap-anywhere"><Situation row={row} /></div>
            <AnswerLink row={row} />
          </Card>
        </li>
      ))}
    </ul>
  );
}

function RequestTable({ rows }: { rows: OwnershipRequest[] }) {
  return (
    <Card className="py-0">
      <Table>
        <TableCaption className="sr-only">Pedidos sobre quem trouxe</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead>Cliente</TableHead>
            <TableHead>Mudança</TableHead>
            <TableHead>Pedido</TableHead>
            <TableHead>Situação</TableHead>
            <TableHead>
              <span className="sr-only">Ação</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row) => (
            <TableRow key={row.id}>
              <TableCell className="min-w-48 space-y-1 whitespace-normal">
                <Customer row={row} />
                <Reason row={row} />
              </TableCell>
              <TableCell className="min-w-32 whitespace-normal wrap-anywhere"><Change row={row} /></TableCell>
              <TableCell className="min-w-32 whitespace-normal wrap-anywhere"><Asked row={row} /></TableCell>
              <TableCell className="min-w-32 whitespace-normal wrap-anywhere"><Situation row={row} /></TableCell>
              <TableCell><AnswerLink row={row} /></TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Card>
  );
}
