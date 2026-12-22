"use client";

import { useCallback, useRef } from "react";
import { Gauge } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { Delayed } from "@/components/shared/delayed";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { pageForbidden, tooManyAttempts } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useSubscription } from "../api/use-subscription";

type Plan = components["schemas"]["PlanDto"];
type Usage = components["schemas"]["UsageDto"];

const monthFormat = new Intl.DateTimeFormat("pt-BR", { timeZone: "UTC", month: "long", year: "numeric" });

export function PlanPage() {
  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader title="Plano e uso" before={<SettingsBackLink />} />
      <PlanContent />
    </div>
  );
}

function PlanContent() {
  const { data, error, isFetching, refetch } = useSubscription();
  const reloaded = useRef(false);
  const reload = () => {
    reloaded.current = true;
    void refetch();
  };
  const restoreFocus = useCallback((element: HTMLElement | null) => {
    if (!element || !reloaded.current) return;
    reloaded.current = false;
    if (document.activeElement === document.body) element.focus();
  }, []);

  if (error) return <QueryError ref={restoreFocus} error={error} retrying={isFetching} onRetry={reload} />;
  if (!data) return <PlanSkeleton />;
  if (data.status === "preparing" || !data.plan) {
    return (
      <EmptyState
        icon={Gauge}
        title="Estamos preparando seu plano."
        description="Atualize em alguns instantes."
        action={
          <Button
            variant="outline"
            className="h-11 aria-disabled:opacity-50 md:h-9"
            aria-disabled={isFetching}
            onClick={isFetching ? undefined : reload}
          >
            {isFetching ? "Atualizando…" : "Atualizar"}
          </Button>
        }
      />
    );
  }
  return (
    <>
      <PlanCard plan={data.plan} headingRef={restoreFocus} />
      <UsageCard usage={data.usage} />
    </>
  );
}

function PlanCard({ plan, headingRef }: { plan: Plan; headingRef: React.Ref<HTMLHeadingElement> }) {
  const unlimited = plan.published_properties_limit == null && plan.received_leads_limit == null;
  return (
    <Card className="gap-2 p-4">
      <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        Seu plano
      </h2>
      <p className="text-2xl font-semibold">{plan.name}</p>
      {unlimited && <p className="text-sm text-muted-foreground">Sem limite de uso.</p>}
    </Card>
  );
}

function UsageCard({ usage }: { usage: Usage }) {
  const unused = usage.published_properties === 0 && usage.received_leads === 0;
  return (
    <Card className="gap-4 p-4">
      <h2 className="text-base font-semibold">Uso em {monthFormat.format(new Date(`${usage.period}-01T00:00:00Z`))}</h2>
      <dl className="grid gap-4 md:grid-cols-2">
        <Measure
          label="Imóveis publicados"
          value={usage.published_properties}
          text="Conta quando um imóvel é publicado em um portal."
        />
        <Measure
          label="Leads recebidos"
          value={usage.received_leads}
          text="Conta quando um contato chega por um anúncio."
        />
      </dl>
      {unused && <p className="text-base md:text-sm">Ainda não há uso neste mês.</p>}
      <p className="text-sm text-muted-foreground">A contagem recomeça no dia 1º de cada mês.</p>
    </Card>
  );
}

function Measure({ label, value, text }: { label: string; value: number; text: string }) {
  return (
    <div className="space-y-1">
      <dt className="text-base md:text-sm">{label}</dt>
      <dd className="text-2xl font-semibold tabular-nums">{value.toLocaleString("pt-BR")}</dd>
      <dd className="text-sm text-muted-foreground">{text}</dd>
    </div>
  );
}

function QueryError({
  error,
  retrying,
  onRetry,
  ref,
}: {
  error: Error;
  retrying: boolean;
  onRetry: () => void;
  ref: React.Ref<HTMLDivElement>;
}) {
  const { status, retryAfter } = error instanceof ApiError ? error : {};
  if (status === 401 || status === 403) return <ErrorState ref={ref} {...pageForbidden} />;
  return (
    <ErrorState
      ref={ref}
      description={status === 429 ? tooManyAttempts(retryAfter) : "Não foi possível carregar seu plano."}
      onRetry={onRetry}
      retrying={retrying}
    />
  );
}

function PlanSkeleton() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-6">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-28 w-full" />
        <Skeleton className="h-72 w-full md:h-52" />
      </div>
    </Delayed>
  );
}
