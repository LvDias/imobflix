"use client";

import { DoorOpen } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { BackLink } from "@/components/shared/settings-back-link";
import { Card } from "@/components/ui/card";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { departuresPerPage, useMyDepartures } from "../api/use-record";

export function MyDeparturesPage() {
  const [page, setPage] = useState(1);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useMyDepartures(page);
  const { data } = query;
  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader
        title="Suas saídas"
        description="Só você vê esta página."
        before={<BackLink href="/configuracoes/seguranca">Segurança</BackLink>}
      />
      <section aria-labelledby="saidas" className="space-y-4">
        <h2 id="saidas" ref={headingRef} tabIndex={-1} className="sr-only">
          Imobiliárias
        </h2>
        {query.isPending && <LoadingRows rows={3} />}
        {query.isError && (
          <ErrorState
            description="Não foi possível carregar suas saídas."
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
            title="Nenhuma saída"
            description="Se você sair de uma imobiliária, os detalhes ficam aqui."
          />
        )}
        {data && data.data.length > 0 && (
          <Card className="gap-0 py-0">
            <ul className="divide-y">
              {data.data.map(({ id, agency_name, left_on, commissions_to_answer, open_requests, requests_until }) => (
                <li key={id} className="space-y-1 p-4 text-sm wrap-anywhere">
                  <h3 className="text-base font-semibold">{agency_name ?? "Imobiliária"}</h3>
                  <p>Saída em {formatDay(left_on)}</p>
                  {commissions_to_answer + open_requests > 0 && (
                    <p>
                      {commissions_to_answer + open_requests}{" "}
                      {commissions_to_answer + open_requests === 1 ? "coisa esperando você" : "coisas esperando você"}
                    </p>
                  )}
                  {requests_until && (
                    <p className="font-semibold">
                      Há pedido de cliente para responder até o fim do dia {formatDay(requests_until)}. Sem resposta, os
                      dados são apagados quando nada mais obrigar a guardá-los.
                    </p>
                  )}
                  <Link
                    href={`/configuracoes/seguranca/saidas/${id}`}
                    aria-label={`Ver saída de ${agency_name ?? "imobiliária"}, em ${formatDay(left_on)}`}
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
    </div>
  );
}
