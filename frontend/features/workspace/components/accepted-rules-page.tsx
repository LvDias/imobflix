"use client";

import { ScrollText } from "lucide-react";
import { useRef, useState } from "react";
import { formatDateTime } from "@/components/shared/date-time";
import { Delayed } from "@/components/shared/delayed";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { BackLink } from "@/components/shared/settings-back-link";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { acceptedRulesPerPage, useAcceptedRules, type AcceptedRule } from "../api/use-agency-rule";
import { formatDays } from "./agency-rule-text";
import { usePage } from "./people-section";
import { RuleSheet, useOpener } from "./rule-sheet";

export function AcceptedRulesPage() {
  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader
        title="Regras que aceitei"
        description="As regras das imobiliárias em que você entrou, inclusive das que você deixou. Só você vê esta página."
        before={<BackLink href="/configuracoes/seguranca">Segurança</BackLink>}
      />
      <AcceptedRules />
    </div>
  );
}

function AcceptedRules() {
  const [page, setPage] = usePage("pagina");
  const { data, isError, isFetching, isPending, refetch } = useAcceptedRules(page);
  const [chosen, setChosen] = useState<AcceptedRule>();
  const [open, setOpen] = useState(false);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { remember, onCloseAutoFocus } = useOpener(headingRef);
  const goTo = (next: number) => {
    void setPage(next, { history: "push" });
    headingRef.current?.focus();
  };

  return (
    <section aria-labelledby="regras" className="space-y-4">
      <h2 id="regras" ref={headingRef} tabIndex={-1} className="sr-only">
        Regras
      </h2>
      {isError && (
        <ErrorState
          description="Não foi possível carregar suas regras."
          retrying={isFetching}
          onRetry={() => {
            void refetch();
            headingRef.current?.focus();
          }}
        />
      )}
      {isPending && (
        <Delayed>
          <div aria-busy="true" className="space-y-3">
            <span className="sr-only">Carregando regras…</span>
            {Array.from({ length: 3 }, (_, index) => (
              <Skeleton key={index} className="h-28 w-full md:h-20" />
            ))}
          </div>
        </Delayed>
      )}
      {data?.meta.total === 0 && (
        <EmptyState
          icon={ScrollText}
          title="Nenhuma regra aceita"
          description="Quando você entrar em uma imobiliária, a regra que aceitar aparece aqui."
        />
      )}
      {data && data.data.length === 0 && data.meta.total > 0 && (
        <EmptyState
          icon={ScrollText}
          title="Esta página não existe"
          description="A lista tem menos páginas do que o endereço pede."
          action={
            <Button variant="outline" className="h-11 md:h-9" onClick={() => goTo(1)}>
              Ir para a primeira página
            </Button>
          }
        />
      )}
      {data && data.data.length > 0 && (
        <>
          <Card className="gap-0 py-0">
            <ul className="divide-y">
              {data.data.map((rule) => (
                <li key={rule.id} className="flex flex-col gap-1 p-4 md:flex-row md:items-center md:justify-between md:gap-4">
                  <div className="min-w-0 space-y-1 text-sm">
                    <p className="text-base font-semibold wrap-anywhere">{rule.workspace_name}</p>
                    <p>
                      Prazo de {formatDays(rule.hold_days)} · Versão {rule.text_version}
                    </p>
                    <p className="text-muted-foreground">Aceita em {formatDateTime(rule.accepted_at)}</p>
                  </div>
                  <Button
                    variant="link"
                    className="h-11 self-start px-0 md:h-9 md:self-auto"
                    aria-label={`Ler a regra de ${rule.workspace_name}, aceita em ${formatDateTime(rule.accepted_at)}`}
                    onClick={(event) => {
                      remember(event);
                      setChosen(rule);
                      setOpen(true);
                    }}
                  >
                    Ler a regra
                  </Button>
                </li>
              ))}
            </ul>
          </Card>
          {data.meta.total > acceptedRulesPerPage && (
            <Pagination
              page={page}
              totalPages={Math.ceil(data.meta.total / acceptedRulesPerPage)}
              total={data.meta.total}
              onPageChange={goTo}
            />
          )}
        </>
      )}
      {chosen && (
        <RuleSheet
          title={`Regra aceita em ${chosen.workspace_name}`}
          description={`Aceita em ${formatDateTime(chosen.accepted_at)} · Versão ${chosen.text_version}`}
          version={chosen.text_version}
          holdDays={chosen.hold_days}
          open={open}
          onOpenChange={setOpen}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      )}
    </section>
  );
}
