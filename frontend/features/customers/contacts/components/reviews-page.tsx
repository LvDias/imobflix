"use client";

import { ArrowLeft, CircleAlert, ListChecks } from "lucide-react";
import Link from "next/link";
import { parseAsInteger, parseAsString, useQueryState } from "nuqs";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { rowAfter, useRemovalLanding } from "@/components/shared/focus-next";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { dropDoubt, leavesWithAccess, sayDoubt } from "@/components/shared/lasting-notice";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import {
  reviewsPerPage,
  useIsInAgency,
  useOwnershipReviews,
  useOwnershipWrites,
  type OwnershipReview,
} from "@/features/customers/shared/api/use-ownership";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { MemberName, MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import { ApiError } from "@/lib/api/client";
import { useMediaQuery } from "@/lib/use-media-query";

const focusTitle = () => document.querySelector("h1")?.focus();

export function ReviewsPage() {
  const [pagina, setPagina] = useQueryState("pagina", parseAsInteger.withDefault(1));
  const [person] = useQueryState("pessoa", parseAsString);
  const inAgency = useIsInAgency();
  const allowed = useCanManagePrivacy() && inAgency;
  const page = Math.max(1, pagina);
  const query = useOwnershipReviews(page, allowed, person ?? undefined);
  const wide = useMediaQuery("(min-width: 1024px)");
  const forbidden = !allowed || (query.error instanceof ApiError && query.error.status === 403);
  const total = query.data?.meta.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / reviewsPerPage));
  const rows = query.data?.data ?? [];
  const isPastTheEnd = query.isSuccess && !query.isFetching && page > totalPages;

  useEffect(() => {
    if (isPastTheEnd) void setPagina(totalPages === 1 ? null : totalPages);
  }, [isPastTheEnd, setPagina, totalPages]);

  function retry() {
    focusTitle();
    void query.refetch();
  }

  const Rows = wide ? ReviewTable : ReviewList;
  return (
    <div className="space-y-6">
      <PageHeader
        title="Quem trouxe: revisar"
        description={forbidden ? undefined : "Clientes que os corretores marcaram com “Eu trouxe”."}
        before={
          <Link
            href="/clientes"
            className="inline-flex min-h-11 items-center gap-1 rounded-md text-sm text-primary underline md:min-h-0"
          >
            <ArrowLeft className="size-4" aria-hidden />
            Clientes
          </Link>
        }
      />
      {forbidden && <ErrorState {...pageForbidden} />}
      {!forbidden && person && (
        <p className="text-sm wrap-anywhere">
          Só os clientes que <MemberName id={person} /> marcou.{" "}
          <Link href="/clientes/revisar" className="text-primary underline">
            Ver todos
          </Link>
        </p>
      )}
      {!forbidden && query.isPending && <LoadingRows rows={6} />}
      {!forbidden && query.isLoadingError && (
        <ErrorState description="Não foi possível carregar a lista." retrying={query.isFetching} onRetry={retry} />
      )}
      {!forbidden && query.isRefetchError && (
        <LoadFailure retrying={query.isFetching} onRetry={retry}>
          Não foi possível atualizar a lista.
        </LoadFailure>
      )}
      {!forbidden && query.isSuccess && rows.length === 0 && !isPastTheEnd && !query.isFetching && (
        <EmptyState
          icon={ListChecks}
          title="Nada para revisar"
          description="Os próximos clientes marcados com “Eu trouxe” aparecem aqui."
          action={
            <Button asChild variant="outline" className="h-11 md:h-9">
              <Link href="/clientes">Ver clientes</Link>
            </Button>
          }
        />
      )}
      {!forbidden && rows.length > 0 && (
        <div className="space-y-4">
          <p className="text-sm">
            Marcar como revisado só tira o cliente desta lista. O cadastro e quem trouxe não mudam.
          </p>
          <Rows rows={rows} />
          {total > reviewsPerPage && (
            <Pagination
              page={page}
              totalPages={totalPages}
              total={total}
              onPageChange={(next) => {
                void setPagina(next === 1 ? null : next, { history: "push" });
                focusTitle();
              }}
            />
          )}
          {/* Last: it may arrive late, and must not move what is being pressed. */}
          <MemberNamesFailure focusTitle={focusTitle} />
        </div>
      )}
    </div>
  );
}

const registeredOn = ({ registered_at }: OwnershipReview) => formatDay(localDateTime(registered_at).date);

function CustomerLink({ row }: { row: OwnershipReview }) {
  return (
    <Link href={`/clientes/${row.contact_id}`} className="font-semibold text-primary underline wrap-anywhere">
      {row.name}
    </Link>
  );
}

function Repeated({ row }: { row: OwnershipReview }) {
  return (
    <div className="space-y-1 text-sm">
      <p className="flex items-center gap-1 font-semibold text-warning">
        <CircleAlert className="size-4 shrink-0" aria-hidden />
        Parece repetido
      </p>
      <p>A imobiliária já tinha um cliente com o mesmo documento ou WhatsApp.</p>
      {row.older_contact_id && (
        <Link
          href={`/clientes/${row.older_contact_id}`}
          aria-label={`Ver o cadastro anterior, parecido com ${row.name}`}
          className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
        >
          Ver o cadastro anterior
        </Link>
      )}
    </div>
  );
}

function ReviewButton({ row }: { row: OwnershipReview }) {
  const landingRef = useRemovalLanding();
  const { review } = useOwnershipWrites();
  const [pending, setPending] = useState(false);
  const doubt = `review-${row.contact_id}`;

  async function mark(button: HTMLElement) {
    const line = button.closest<HTMLElement>("li, tr");
    landingRef.current = (line && rowAfter(line)) ?? document.querySelector("h1");
    setPending(true);
    try {
      const isReviewed = await review(row);
      dropDoubt(doubt);
      if (isReviewed) toast.success("Marcado como revisado.");
      else toast.info("Este cliente não está mais na lista.");
    } catch (error) {
      const next = "veja a lista: se ele ainda estiver nela, marque de novo";
      if (error instanceof Error && isUnconfirmed(error)) {
        leavesWithAccess(sayDoubt(doubt, maybeDone(error, `o cliente ${row.name} foi marcado como revisado`, next)));
      } else if (error instanceof Error) toast.error(failureText(error));
      setPending(false);
    }
  }

  return (
    <Button
      variant="outline"
      className="h-11 w-full aria-disabled:opacity-50 md:h-9 lg:w-auto"
      aria-label={`Marcar como revisado: ${row.name}`}
      aria-disabled={pending}
      onClick={(event) => {
        if (!pending) void mark(event.currentTarget);
      }}
    >
      Marcar como revisado
    </Button>
  );
}

function ReviewList({ rows }: { rows: OwnershipReview[] }) {
  return (
    <ul className="space-y-3">
      {rows.map((row) => (
        <li key={row.contact_id} tabIndex={-1} className="rounded-xl">
          <Card className="gap-3 p-4">
            <CustomerLink row={row} />
            <p className="text-sm wrap-anywhere">
              <MemberName id={row.owner_id} /> marcou “Eu trouxe” em {registeredOn(row)}
            </p>
            {row.is_repeated && <Repeated row={row} />}
            <ReviewButton row={row} />
          </Card>
        </li>
      ))}
    </ul>
  );
}

function ReviewTable({ rows }: { rows: OwnershipReview[] }) {
  return (
    <Card className="py-0">
      <Table>
        <TableCaption className="sr-only">Clientes marcados com “Eu trouxe”</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead>Cliente</TableHead>
            <TableHead>Quem trouxe</TableHead>
            <TableHead>Registrado em</TableHead>
            <TableHead>Situação</TableHead>
            <TableHead>
              <span className="sr-only">Ação</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row) => (
            <TableRow key={row.contact_id} tabIndex={-1}>
              <TableCell className="min-w-40 whitespace-normal">
                <CustomerLink row={row} />
              </TableCell>
              <TableCell className="min-w-32 whitespace-normal wrap-anywhere">
                <MemberName id={row.owner_id} />
              </TableCell>
              <TableCell className="tabular-nums">{registeredOn(row)}</TableCell>
              <TableCell className="whitespace-normal">
                {row.is_repeated ? <Repeated row={row} /> : <span className="text-muted-foreground">Sem repetição</span>}
              </TableCell>
              <TableCell>
                <ReviewButton row={row} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Card>
  );
}
