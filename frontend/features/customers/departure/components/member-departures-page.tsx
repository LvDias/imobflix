"use client";

import { DoorOpen } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { BackLink } from "@/components/shared/settings-back-link";
import { Card } from "@/components/ui/card";
import { useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { ApiError } from "@/lib/api/client";
import { departuresPerPage, useMemberDepartures } from "../api/use-record";
import { BrokerRequests } from "./broker-requests";
import { DepartedCustomerSearch } from "./departed-customer-search";
import { ErasuresToConfirm } from "./erasures-to-confirm";

export const useSeesDepartures = () => {
  const canManage = useCanManagePrivacy();
  return useIsInAgency() && canManage;
};

export function MemberDeparturesPage() {
  const [page, setPage] = useState(1);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const allowed = useSeesDepartures();
  const query = useMemberDepartures(page, allowed);
  const forbidden = !allowed || (query.error instanceof ApiError && query.error.status === 403);
  const data = forbidden ? undefined : query.data;
  return (
    <div className="space-y-6">
      <PageHeader title="Quem saiu" before={<BackLink href="/configuracoes/membros">Membros</BackLink>} />
      {forbidden && <ErrorState {...pageForbidden} />}
      {!forbidden && <ErasuresToConfirm />}
      {!forbidden && <BrokerRequests />}
      {!forbidden && (
        <section aria-labelledby="quem-saiu" className="space-y-4">
          <h2 id="quem-saiu" ref={headingRef} tabIndex={-1} className="sr-only">
            Pessoas
          </h2>
          {query.isPending && <LoadingRows rows={4} />}
          {query.isError && (
            <ErrorState
              description="Não foi possível carregar quem saiu."
              retrying={query.isFetching}
              onRetry={() => {
                headingRef.current?.focus();
                void query.refetch();
              }}
            />
          )}
          {data?.meta.total === 0 && (
            <EmptyState
              icon={DoorOpen}
              title="Ninguém saiu"
              description="Quando alguém sair da imobiliária, os detalhes ficam aqui."
            />
          )}
          {data && data.data.length > 0 && (
            <Card className="gap-0 py-0">
              <ul className="divide-y">
                {data.data.map(({ id, member_name, left_on, held_deals, deals_to_answer, without_commission, contests_to_answer }) => (
                  <li key={id} className="space-y-1 p-4 text-sm wrap-anywhere">
                    <h3 className="text-base font-semibold">{member_name ?? "Corretor"}</h3>
                    <p>Saiu em {formatDay(left_on)}</p>
                    {deals_to_answer > 0 && <p className="font-semibold">Esperam por você: {deals_to_answer}</p>}
                    {held_deals > 0 && (
                      <p>
                        {held_deals} {held_deals === 1 ? "negócio retido" : "negócios retidos"}
                      </p>
                    )}
                    {without_commission > 0 && <p>Comissão pendente</p>}
                    {contests_to_answer > 0 && <p>Contestação para responder</p>}
                    <Link
                      href={`/configuracoes/membros/saidas/${id}`}
                      aria-label={`Ver saída de ${member_name ?? "corretor"}, em ${formatDay(left_on)}`}
                      className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
                    >
                      Ver saída
                    </Link>
                  </li>
                ))}
              </ul>
            </Card>
          )}
          {data && data.meta.total > departuresPerPage && (
            <Pagination
              page={page}
              totalPages={Math.ceil(data.meta.total / departuresPerPage)}
              total={data.meta.total}
              onPageChange={(next) => {
                setPage(next);
                headingRef.current?.focus();
              }}
            />
          )}
        </section>
      )}
      {!forbidden && !query.isPending && data?.meta.total !== 0 && <DepartedCustomerSearch />}
    </div>
  );
}
