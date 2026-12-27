"use client";

import Link from "next/link";
import { notFound } from "next/navigation";
import { ErrorState } from "@/components/shared/error-state";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { BackLink } from "@/components/shared/settings-back-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useDeparturePreview, useRereadDeparture, type DeparturePreview } from "../api/use-departure";
import { ConfirmDeparture, GoToEnd } from "./confirm-departure";
import { DepartingProperties, PropertiesLeftBehind, PropertiesTotal } from "./departing-properties";
import { DepartureSummary } from "./departure-summary";
import { amountsText, dealsText, firstOnesText, heldSummary, pausedHoldText, removeEffect } from "./departure-texts";
import { ClosedSection } from "./folded-section";
import { HeldDeals, OtherDeals, Section } from "./held-deals";

export function RemovePage({ memberId }: { memberId: string }) {
  const { data: user } = useCurrentUser();
  const inAgency = useIsInAgency();
  const canManage = useCanManagePrivacy();
  const isOn = Boolean(user?.departures_enabled);
  const allowed = isOn && inAgency && canManage && Boolean(user?.workspace?.permissions.includes("member:write"));
  const query = useDeparturePreview(memberId, allowed);
  const reread = useRereadDeparture(query);
  if (user && !isOn) notFound();
  const status = query.error instanceof ApiError ? query.error.status : undefined;
  const forbidden = !allowed || status === 403;
  const name = query.data?.member?.name;

  return (
    <div className="space-y-6">
      <PageHeader
        title={name && !forbidden ? `Remover ${name}` : "Remover da imobiliária"}
        description={
          forbidden || status === 404
            ? undefined
            : "Confira o que sai da imobiliária e o que fica. Nada muda até você confirmar no fim."
        }
        before={<BackLink href="/configuracoes/membros">Membros</BackLink>}
      />
      {forbidden && <ErrorState {...pageForbidden} />}
      {!forbidden && query.isPending && <LoadingRows rows={6} />}
      {!forbidden && status === 404 && (
        <ErrorState title="Pessoa não encontrada" description="Esta pessoa já não faz parte da conta." />
      )}
      {!forbidden && query.isError && !query.data && status !== 404 && (
        <ErrorState
          description="Não foi possível carregar o que sai da imobiliária."
          retrying={query.isFetching}
          onRetry={() => void query.refetch()}
        />
      )}
      {!forbidden && status !== 404 && query.data && name && (
        <ConfirmDeparture
          memberId={memberId}
          preview={query.data}
          onReread={reread}
          changed={[
            "Algo mudou desde que você abriu esta página. Nada foi feito. Confira de novo antes de remover.",
            "Algo mudou desde que você abriu esta página. Nada foi feito. Não foi possível carregar os dados novos: recarregue a página antes de remover.",
          ]}
          texts={{
            button: `Remover ${name}`,
            title: `Remover ${name}?`,
            effect: removeEffect(query.data, name),
            submit: "Remover",
            pending: "Removendo…",
            notDone: `A remoção de ${name} não foi feita.`,
            unsure: `Não deu para confirmar se ${name} saiu da imobiliária. Confira em Quem saiu antes de tentar de novo.`,
            proof: { label: "Ver quem saiu", href: "/configuracoes/membros/saidas" },
            done: { path: "/configuracoes/membros/saidas", notice: `${name} não faz mais parte da imobiliária.` },
            gone: { path: "/configuracoes/membros", notice: "Esta pessoa já não faz parte da conta." },
          }}
        >
          <Preview preview={query.data} name={name} />
        </ConfirmDeparture>
      )}
    </div>
  );
}

function Preview({ preview, name }: { preview: DeparturePreview; name: string }) {
  const { goes, held, stays, held_until, hold_days, held_deals, ownership_reviews } = preview;
  const { attended_by_colleagues, removed_customers, held_customers, held_customers_total, is_delivery_paused, properties, has_referrals } = preview;
  return (
    <>
      <DepartureSummary
        rows={[
          {
            label: "Saem da imobiliária",
            value: (
              <>
                <p>{amountsText(goes)}</p>
                <PropertiesTotal total={properties.goes.total} />
              </>
            ),
          },
          {
            label: "Ficam retidos",
            value:
              held.deals === 0 ? (
                "Nenhum negócio"
              ) : (
                <>
                  <p>{dealsText(held.deals)}</p>
                  <PropertiesTotal total={properties.held.total} />
                  {held_until && (
                    <p className="font-normal wrap-anywhere">
                      Até o fim do dia {formatDay(held_until)}
                      {hold_days && `, pelo prazo de ${hold_days} ${hold_days === 1 ? "dia" : "dias"} que ${name} aceitou`}
                    </p>
                  )}
                  {held_until && is_delivery_paused && (
                    <p className="font-normal">{pausedHoldText} Mas o negócio só pode ser fechado até o último dia.</p>
                  )}
                </>
              ),
          },
          {
            label: "Ficam na imobiliária",
            value: (
              <>
                <p>{amountsText(stays)}</p>
                <PropertiesTotal total={properties.stays.total} suffix=" sem captador" />
              </>
            ),
          },
        ]}
      />
      <GoToEnd />
      <Section title="O que acontece">
        <ul className="list-disc space-y-2 pl-5 text-sm wrap-anywhere">
          <li>{name} perde o acesso na hora.</li>
          <li>
            Os clientes que {name} trouxe saem da imobiliária agora, também para você, com os negócios que não estão
            retidos nem fechados. Eles são entregues ao corretor.
          </li>
          <li>Os clientes da imobiliária que {name} atendia ficam sem responsável.</li>
          {attended_by_colleagues > 0 && (
            <li>
              {attended_by_colleagues === 1
                ? "1 cliente que sai é atendido por outras pessoas da equipe, que perdem o acesso."
                : `${attended_by_colleagues} clientes que saem são atendidos por outras pessoas da equipe, que perdem o acesso.`}
            </li>
          )}
          {removed_customers > 0 && (
            <li>
              {removed_customers === 1
                ? `1 cliente que ${name} tinha removido continua`
                : `${removed_customers} clientes que ${name} tinha removido continuam`}{" "}
              em Clientes removidos.
            </li>
          )}
          <PropertiesLeftBehind properties={properties} who={name} />
          {has_referrals && (goes.customers > 0 || held.customers > 0) && (
            <li>Quem indicou um cliente só vai para o corretor, com a observação e o motivo de não valer, se só ele registrou e se quem indicou também for.</li>
          )}
          <li>{name} recebe um e-mail e vê o que foi e o que ficou, sem dados que não podia ver.</li>
        </ul>
      </Section>
      {ownership_reviews && ownership_reviews.total > 0 && (
        <Alert role="note">
          <AlertDescription className="text-foreground">
            <p>
              {ownership_reviews.total === 1
                ? "1 cliente marcado com “Eu trouxe” ainda não foi revisado."
                : `${ownership_reviews.total} clientes marcados com “Eu trouxe” ainda não foram revisados.`}
              {ownership_reviews.repeated > 0 &&
                ` ${ownership_reviews.repeated} ${ownership_reviews.repeated === 1 ? "parece repetido" : "parecem repetidos"}.`}
            </p>
            <p>Mudar quem trouxe depende de {name} aceitar.</p>
            <Link
              href={`/clientes/revisar?pessoa=${preview.member?.id}`}
              className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
            >
              Revisar quem trouxe
            </Link>
          </AlertDescription>
        </Alert>
      )}
      <div className="space-y-2">
        {held_deals.length > 0 && (
          <ClosedSection title="Negócios retidos" summary={heldSummary(held.deals)}>
            <p className="text-sm">Você pode fechar, marcar como perdido ou liberar cada um depois.</p>
            <HeldDeals deals={held_deals} who={name} />
            {held.deals > held_deals.length && (
              <p className="text-sm text-muted-foreground">{firstOnesText(held_deals.length, held.deals)}</p>
            )}
            {held_customers.length > 0 && <OtherDeals customers={held_customers} total={held_customers_total} who={name} />}
          </ClosedSection>
        )}
        <DepartingProperties properties={properties} who={name} />
      </div>
    </>
  );
}
