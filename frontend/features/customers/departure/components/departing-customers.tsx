"use client";

import { cn } from "cn";
import { useRef, useState } from "react";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { staysOutOfAddress } from "@/features/customers/shared/components/private-search";
import { ResultMessage } from "@/features/customers/shared/components/result-message";
import { SearchField } from "@/features/customers/shared/components/search-field";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { customersPerPage, useDepartingCustomers, type DepartingCustomer, type Group } from "../api/use-departure";
import { CustomerPartsSheet } from "./customer-parts-sheet";
import { dealName, firstOnesText, seenDealsText } from "./departure-texts";
import { ClosedSection } from "./folded-section";

type Props = { group: Group; title: string };

// `summary` counts by the preview, never by the list, which is only read when it is opened.
export function DepartingCustomers({ summary, ...props }: Props & { summary: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <ClosedSection ref={headingRef} title={props.title} summary={summary}>
      <CustomerList {...props} headingRef={headingRef} />
    </ClosedSection>
  );
}

function CustomerList({ group, title, headingRef }: Props & { headingRef: React.RefObject<HTMLHeadingElement | null> }) {
  const searchRef = useRef<HTMLInputElement>(null);
  // Neither goes in the address: one is a name, and the page has two lists.
  const [search, setSearch] = useState("");
  const [page, setPage] = useState(1);
  const [chosen, setChosen] = useState<DepartingCustomer>();
  const parts = useSheet(headingRef);
  // The search is only by name, and goes in the address of the request.
  const refused = staysOutOfAddress(search);
  const query = useDepartingCustomers(group, refused ? "" : search, page);
  // The empty answer of an earlier search says nothing about this one.
  const awaited = query.isPlaceholderData && query.data?.meta.total === 0;
  const total = awaited ? undefined : query.data?.meta.total;
  const totalPages = Math.max(1, Math.ceil((total ?? 0) / customersPerPage));
  // The list got shorter while the person was on its last page.
  if (query.isSuccess && !query.isFetching && page > totalPages) setPage(totalPages);

  return (
    <>
      <div className="md:max-w-md">
        <SearchField
          ref={searchRef}
          label={`Buscar por nome em “${title}”`}
          search={search}
          onSearch={(text) => {
            setSearch(text);
            setPage(1);
          }}
        />
      </div>
      <ResultMessage
        scope={search}
        text={
          total === undefined || query.isPlaceholderData || !search || refused
            ? undefined
            : `${total} ${total === 1 ? "cliente encontrado" : "clientes encontrados"}.`
        }
      />
      {refused && (
        <p role="status" className="text-sm text-muted-foreground">
          Busque pelo nome do cliente. Números não entram nesta busca.
        </p>
      )}
      {!refused && (query.isPending || awaited) && <LoadingRows rows={4} />}
      {query.isError && (
        <LoadFailure
          retrying={query.isFetching}
          onRetry={() => {
            headingRef.current?.focus();
            void query.refetch();
          }}
        >
          Não foi possível carregar estes clientes.
        </LoadFailure>
      )}
      {!refused && total === 0 && (
        <p className="text-sm text-muted-foreground">{search ? "Nenhum cliente com este nome." : "Nenhum cliente."}</p>
      )}
      {!refused && query.data && query.data.data.length > 0 && (
        <div aria-busy={query.isPlaceholderData} className={cn("space-y-4", query.isPlaceholderData && "opacity-60")}>
          <Card className="py-0">
            <ul className="divide-y px-4">
              {query.data.data.map((customer) => (
                <li key={customer.id} className="flex flex-col gap-3 py-4 md:flex-row md:items-start md:justify-between">
                  <div className="min-w-0 space-y-1 text-sm wrap-anywhere">
                    <h3 className="font-semibold">{customer.name}</h3>
                    <p>{seenDealsText(customer.deals)}</p>
                    {group === "goes" &&
                      customer.closed_deals.map(({ property_title, closed_on }, index) => (
                        <p key={index} className="text-muted-foreground">
                          {dealName(property_title)}: o negócio fechado em {formatDay(closed_on)} fica na imobiliária.
                          Você guarda o imóvel e a data.
                        </p>
                      ))}
                    {group === "goes" && customer.closed_deals_total > customer.closed_deals.length && (
                      <p className="text-muted-foreground">
                        Negócios fechados: {firstOnesText(customer.closed_deals.length, customer.closed_deals_total)}
                      </p>
                    )}
                  </div>
                  {group === "goes" && (
                    <Button
                      variant="outline"
                      className="h-11 shrink-0 md:h-9"
                      aria-label={`Ver o que vai e o que fica de ${customer.name}`}
                      onClick={(event) => {
                        setChosen(customer);
                        parts.show(event.currentTarget);
                      }}
                    >
                      Ver o que vai e o que fica
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          </Card>
          {total !== undefined && total > customersPerPage && (
            <Pagination
              page={page}
              totalPages={totalPages}
              total={total}
              onPageChange={(next) => {
                setPage(next);
                headingRef.current?.focus();
              }}
            />
          )}
        </div>
      )}
      {chosen && <CustomerPartsSheet key={chosen.id} customer={chosen} sheet={parts.sheet} />}
    </>
  );
}
