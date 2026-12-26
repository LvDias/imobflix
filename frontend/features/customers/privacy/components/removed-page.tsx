"use client";

import { useQueryClient } from "@tanstack/react-query";
import { cn } from "cn";
import { ArrowLeft, SearchX, UserRoundX } from "lucide-react";
import Link from "next/link";
import { parseAsInteger, useQueryState } from "nuqs";
import { useRef, useState } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { focusNext, rowAfter, useLandingAfterRow } from "@/components/shared/focus-next";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { AskErasureSheet } from "@/features/customers/shared/components/ask-erasure-sheet";
import { useCanManagePrivacy, useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { staysOutOfAddress } from "@/features/customers/shared/components/private-search";
import { ResultMessage } from "@/features/customers/shared/components/result-message";
import { SearchField } from "@/features/customers/shared/components/search-field";
import { useSheet, type SheetControl } from "@/features/customers/shared/components/use-sheet";
import { WhatHappensToProperties } from "@/features/customers/shared/components/what-happens-to-properties";
import { ApiError } from "@/lib/api/client";
import { useMediaQuery } from "@/lib/use-media-query";
import { removedKey, removedPerPage, useRemovedContacts, type RemovedContact } from "../api/use-privacy";
import { AnonymizeSheet } from "./anonymize-sheet";
import { ExportSheet } from "./export-sheet";
import { RestoreSheet } from "./restore-sheet";
import { removedCustomers } from "./use-final-write";
import { WhatIsErased } from "./what-is-erased";

const headingRef = {
  get current() {
    return document.querySelector("h1");
  },
};
const focusTitle = () => headingRef.current?.focus();

// `children`: where else to look, after a search that found nobody.
export function RemovedPage({ children }: { children?: React.ReactNode }) {
  const queryClient = useQueryClient();
  const [pagina, setPagina] = useQueryState("pagina", parseAsInteger.withDefault(1));
  // Never in the address: it names somebody who may ask to be forgotten.
  const [search, setSearch] = useState("");
  const [person, setPerson] = useState<RemovedContact>();
  const searchRef = useRef<HTMLInputElement>(null);
  const canManage = useCanManagePrivacy();
  const canExport = useCanSeeDocuments() && canManage;
  const wide = useMediaQuery("(min-width: 768px)");
  const openerRef = useRef<HTMLElement>(null);
  const exporting = useSheet(headingRef);
  const anonymizing = useSheet(headingRef);
  const asking = useSheet(headingRef);
  const restoring = useSheet(headingRef);
  const nextRowRef = useRef<HTMLElement>(null);
  // Half a CPF looks like the end of a phone, and would go in the address of the request.
  const refused = staysOutOfAddress(search);
  const page = Math.max(1, pagina);
  const query = useRemovedContacts(search, page, canManage && !refused);
  const forbidden = !canManage || (query.error instanceof ApiError && query.error.status === 403);
  // The empty answer of an earlier search says nothing about this one.
  const awaited = query.isPlaceholderData && query.data?.meta.total === 0;
  const total = awaited ? undefined : query.data?.meta.total;
  const totalPages = Math.max(1, Math.ceil((total ?? 0) / removedPerPage));
  const people = query.data?.data ?? [];

  // Someone else may have erased the person meanwhile.
  const readingAgain = ({ sheet }: SheetControl): SheetControl["sheet"] => ({
    ...sheet,
    onOpenChange(open) {
      sheet.onOpenChange(open);
      if (!open) void queryClient.invalidateQueries({ queryKey: removedKey });
    },
  });

  function goTo(next: number) {
    void setPagina(next === 1 ? null : next, { history: "push" });
    focusTitle();
  }
  function retry() {
    focusTitle();
    void query.refetch();
  }

  function finishRestoring() {
    restoring.landOn(() => (nextRowRef.current?.isConnected ? nextRowRef.current : null));
    restoring.sheet.onOpenChange(false);
    // The only one of its page: the page goes with it.
    if (page > 1 && people.length === 1) void setPagina(page === 2 ? null : page - 1);
  }

  const rows = {
    people,
    onExport: canExport
      ? (chosen: RemovedContact, opener: HTMLElement) => {
          setPerson(chosen);
          exporting.show(opener);
        }
      : undefined,
    onRestore(chosen: RemovedContact, opener: HTMLElement) {
      setPerson(chosen);
      const row = opener.closest<HTMLElement>("tr, li");
      nextRowRef.current = row && rowAfter(row);
      restoring.show(opener);
    },
    onErase(chosen: RemovedContact, opener: HTMLElement) {
      setPerson(chosen);
      openerRef.current = opener;
      (chosen.takes_a_request ? asking : anonymizing).show(opener);
      // The list may come back, without the button, before the sheet has closed.
      const row = opener.closest<HTMLElement>("tr, li");
      asking.landOn(() => [opener, row].find((place) => place?.isConnected) ?? null);
    },
  };

  return (
    <div className="space-y-6">
      <PageHeader
        title="Clientes removidos"
        description={
          forbidden
            ? undefined
            : "Eles saíram das listas, mas os dados continuam guardados até serem apagados de vez."
        }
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
      {forbidden ? (
        <ErrorState {...pageForbidden} />
      ) : (
        <>
          <div className="space-y-2 md:max-w-md">
            <SearchField
              isPrivate
              ref={searchRef}
              label="Buscar por nome ou WhatsApp"
              search={search}
              onSearch={(text) => {
                setSearch(text);
                void setPagina(null);
              }}
            />
            <p role="status" className="text-sm text-muted-foreground empty:sr-only">
              {refused &&
                "Aqui não dá para buscar por CPF, CNPJ ou só uma parte do telefone. Digite o telefone inteiro, com o DDD entre parênteses."}
            </p>
          </div>
          <ResultMessage
            scope={search}
            text={
              total === undefined || query.isPlaceholderData || refused
                ? undefined
                : total === 0
                  ? "Nenhum cliente encontrado."
                  : `${total} ${total === 1 ? "cliente encontrado" : "clientes encontrados"}.`
            }
          />
          {!refused && (
            <>
              {(query.isPending || awaited) && <LoadingRows rows={6} />}
              {query.isLoadingError && (
                <ErrorState
                  description="Não foi possível carregar os clientes removidos."
                  retrying={query.isFetching}
                  onRetry={retry}
                />
              )}
              {query.isRefetchError && (
                <LoadFailure retrying={query.isFetching} onRetry={retry}>
                  Não foi possível atualizar os clientes removidos.
                </LoadFailure>
              )}
              {total === 0 && !search && (
                <EmptyState
                  icon={UserRoundX}
                  title="Nenhum cliente removido"
                  description="Quando alguém remover um cliente, ele aparece aqui."
                />
              )}
              {total === 0 && search && (
                <>
                  <EmptyState
                    icon={SearchX}
                    title="Nenhum cliente removido com esta busca"
                    description="Se ele foi unido a outro cadastro, procure em Clientes."
                    action={
                      <Button
                        variant="outline"
                        className="h-11 md:h-9"
                        onClick={() => {
                          setSearch("");
                          searchRef.current?.focus();
                        }}
                      >
                        Limpar busca
                      </Button>
                    }
                  />
                  {children}
                </>
              )}
              {total !== undefined && total > 0 && people.length === 0 && (
                <EmptyState
                  icon={UserRoundX}
                  title="Esta página não existe"
                  description="A lista tem menos páginas do que o endereço pede."
                  action={
                    <Button variant="outline" className="h-11 md:h-9" onClick={() => goTo(1)}>
                      Ir para a primeira página
                    </Button>
                  }
                />
              )}
              {total !== undefined && people.length > 0 && (
                <div
                  aria-busy={query.isPlaceholderData}
                  className={cn("space-y-4 transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}
                >
                  {people.some(({ takes_a_request }) => takes_a_request) && (
                    <Link
                      href="/clientes/apagamentos"
                      className="inline-flex min-h-11 items-center text-sm text-primary underline md:min-h-0"
                    >
                      Ver pedidos para apagar dados
                    </Link>
                  )}
                  {wide ? <PeopleTable {...rows} /> : <PeopleCards {...rows} />}
                  {total > removedPerPage && (
                    <Pagination page={page} totalPages={totalPages} total={total} onPageChange={goTo} />
                  )}
                </div>
              )}
            </>
          )}
        </>
      )}
      {person && canExport && <ExportSheet contact={person} list={removedCustomers} sheet={readingAgain(exporting)} />}
      {person && <RestoreSheet contact={person} sheet={readingAgain(restoring)} onRestored={finishRestoring} />}
      {person && !person.takes_a_request && (
        <AnonymizeSheet
          contact={person}
          list={removedCustomers}
          sheet={readingAgain(anonymizing)}
          onExport={
            canExport
              ? () => {
                  anonymizing.landOn(() => (document.activeElement instanceof HTMLElement ? document.activeElement : null));
                  anonymizing.sheet.onOpenChange(false);
                  if (openerRef.current) exporting.show(openerRef.current);
                }
              : undefined
          }
        />
      )}
      {person?.takes_a_request && (
        <AskErasureSheet contact={person} isRemoved control={{ ...asking, sheet: readingAgain(asking) }}>
          {(id, preview) => (
            <>
              <WhatIsErased id={id} deals={preview.deals_with_other_people} />
              <WhatHappensToProperties id={`${id}-properties`} preview={preview} />
            </>
          )}
        </AskErasureSheet>
      )}
    </div>
  );
}

type Act = (person: RemovedContact, opener: HTMLElement) => void;
type PeopleProps = { people: RemovedContact[]; onExport?: Act; onRestore: Act; onErase: Act };
type RowProps = Omit<PeopleProps, "people"> & { person: RemovedContact };

const removedDay = ({ removed_at }: RemovedContact) => formatDay(localDateTime(removed_at).date);

function useRow<Element extends HTMLElement>() {
  const rowRef = useRef<Element>(null);
  useLandingAfterRow(rowRef, headingRef);
  return rowRef;
}

// The button leaves when the list comes back with the request open.
function staysOnRow(button: HTMLButtonElement) {
  const row = button.closest<HTMLElement>("tr, li");
  return () => {
    if (row && document.activeElement === button) setTimeout(focusNext, 0, row, row);
  };
}

function Actions({ person, onExport, onRestore, onErase, className }: RowProps & { className: string }) {
  const { name, whatsapp_last_digits, takes_a_request, has_open_request } = person;
  // Someone else brought the customer, and may contest.
  const erase = takes_a_request ? "Pedir para apagar" : "Anonimizar";
  const who = `${name}, ${whatsapp_last_digits ? `WhatsApp final ${whatsapp_last_digits}` : `removido em ${removedDay(person)}`}`;
  return (
    <>
      {onExport && (
        <Button
          variant="outline"
          className={className}
          aria-label={`Exportar dados de ${who}`}
          onClick={(event) => onExport(person, event.currentTarget)}
        >
          Exportar dados
        </Button>
      )}
      {takes_a_request && has_open_request ? (
        <p className="flex items-center text-sm">Pedido em aberto</p>
      ) : (
        <>
          <Button
            ref={staysOnRow}
            variant="outline"
            className={className}
            aria-label={`Restaurar ${who}`}
            onClick={(event) => onRestore(person, event.currentTarget)}
          >
            Restaurar
          </Button>
          <Button
            ref={staysOnRow}
            variant="outline"
            className={cn(className, "text-destructive")}
            aria-label={`${erase} ${takes_a_request ? "dados de " : ""}${who}`}
            onClick={(event) => onErase(person, event.currentTarget)}
          >
            {erase}
          </Button>
        </>
      )}
    </>
  );
}

function PeopleTable({ people, ...actions }: PeopleProps) {
  return (
    <Card className="py-0">
      <Table>
        <TableCaption className="sr-only">Clientes removidos</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead>Nome</TableHead>
            <TableHead>WhatsApp</TableHead>
            <TableHead>Removido em</TableHead>
            <TableHead>
              <span className="sr-only">Ações</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {people.map((person) => (
            <PersonRow key={person.id} person={person} {...actions} />
          ))}
        </TableBody>
      </Table>
    </Card>
  );
}

function PersonRow(props: RowProps) {
  const { person } = props;
  return (
    <TableRow ref={useRow<HTMLTableRowElement>()} tabIndex={-1}>
      <TableCell className="min-w-40 whitespace-normal wrap-anywhere">{person.name}</TableCell>
      <TableCell className="tabular-nums">
        {person.whatsapp_last_digits ? (
          <>
            <span className="sr-only">WhatsApp com </span>final {person.whatsapp_last_digits}
          </>
        ) : (
          <span className="text-muted-foreground">Não informado</span>
        )}
      </TableCell>
      <TableCell className="tabular-nums">
        <time dateTime={person.removed_at}>{removedDay(person)}</time>
      </TableCell>
      <TableCell>
        <div className="flex flex-wrap justify-end gap-2">
          <Actions {...props} className="h-8" />
        </div>
      </TableCell>
    </TableRow>
  );
}

function PeopleCards({ people, ...actions }: PeopleProps) {
  return (
    <ul className="space-y-3">
      {people.map((person) => (
        <PersonCard key={person.id} person={person} {...actions} />
      ))}
    </ul>
  );
}

function PersonCard(props: RowProps) {
  const { person } = props;
  return (
    <li ref={useRow<HTMLLIElement>()} tabIndex={-1}>
      <Card className="gap-3 p-4">
        <p className="font-semibold wrap-anywhere">{person.name}</p>
        <p className="text-sm tabular-nums">
          {person.whatsapp_last_digits && `WhatsApp final ${person.whatsapp_last_digits} · `}
          Removido em <time dateTime={person.removed_at}>{removedDay(person)}</time>
        </p>
        <div className="flex flex-wrap gap-2">
          <Actions {...props} className="h-11 flex-1" />
        </div>
      </Card>
    </li>
  );
}
