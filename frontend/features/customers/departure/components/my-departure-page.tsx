"use client";

import { useCallback, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { PageHeader } from "@/components/shared/page-header";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { SaveFailure } from "@/components/shared/save-failure";
import { BackLink } from "@/components/shared/settings-back-link";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import {
  hasTerm,
  isWaiting,
  useMyDeparture,
  useMyDepartureWrites,
  type MyDeparture,
  type SettledDeal,
} from "../api/use-record";
import { ContestSheet } from "./contest-sheet";
import { CustomerRequests } from "./customer-requests";
import { dealName, pausedHoldText, unseenDeal } from "./departure-texts";
import { Section } from "./held-deals";
import { MyCustomers, MyProperties, useOwnAccount } from "./my-arrivals";
import { KnownCustomerSearch } from "./known-customer-search";
import { commissionText, reasonErased } from "./record-texts";
import { titleRef } from "./title-ref";
import { useFocusWhenAnswered } from "./use-focus-when-answered";

const titleOf = (deal: SettledDeal) => (deal.is_seen ? dealName(deal.property_title) : unseenDeal);
const nameOf = (deal: SettledDeal) => deal.customer_name ?? titleOf(deal);
const awaitsAnswer = ({ commission }: SettledDeal) => Boolean(commission && !commission.answer);

export function MyDeparturePage({ id }: { id: string }) {
  const { own } = useOwnAccount();
  const query = useMyDeparture(id, Boolean(own));
  const { data } = query;
  const isMissing = query.error instanceof ApiError && query.error.status === 404;
  const departure = isMissing ? undefined : data?.data;
  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader
        title={departure?.agency_name ? `Sua saída de ${departure.agency_name}` : "Sua saída"}
        description={departure && leftText(departure)}
        before={<BackLink href="/configuracoes/seguranca/saidas">Suas saídas</BackLink>}
      />
      {query.isPending && <LoadingRows rows={6} />}
      {isMissing && <ErrorState title="Saída não encontrada" description="Confira o endereço ou volte para Suas saídas." />}
      {query.isError && !data && !isMissing && (
        <ErrorState
          description="Não foi possível carregar a sua saída."
          retrying={query.isFetching}
          onRetry={() => {
            titleRef.current?.focus();
            void query.refetch();
          }}
        />
      )}
      {/* The same with a request or without one. Nothing here may say that what waits is safe. */}
      {departure?.is_delivery_paused &&
        (isWaiting(departure) || hasTerm(departure)) && (
          <p className="text-sm">
            A entrega está parada no momento.
            {hasTerm(departure) &&
              " Se um cliente pedir para apagar os dados dele, o prazo para você responder continua valendo: sem resposta, os dados desse cliente são apagados quando nada mais obrigar a guardá-los."}
          </p>
        )}
      {departure && <CustomerRequests departureId={id} hasProperties={Boolean(data?.properties.length)} />}
      {departure && data && (
        <>
          <MyCustomers departure={departure} />
          <MyProperties departure={departure} rows={data.properties} />
        </>
      )}
      {departure && data && <Deals departureId={id} deals={data.deals} isPaused={departure.is_delivery_paused} />}
      {departure && <KnownCustomerSearch departureId={id} />}
    </div>
  );
}

const leftText = ({ left_on, was_removed }: MyDeparture) =>
  `${was_removed ? "A imobiliária encerrou a sua participação" : "Você saiu"} em ${formatDay(left_on)}. Só você vê esta página. A imobiliária vê as suas respostas sobre negócios e comissões. Em cada pedido de cliente, dizemos se ela vê.`;

function Deals({ departureId, deals, isPaused }: { departureId: string; deals: SettledDeal[]; isPaused: boolean }) {
  const items = useRef(new Map<string, HTMLElement>());
  const [chosen, setChosen] = useState<SettledDeal>();
  // Kept here because a read can take the deal to another group, which mounts its row again.
  const [failures, setFailures] = useState<Record<string, Error | undefined>>({});
  const failureOf = (dealId: string) => ({
    failure: failures[dealId],
    setFailure: (failure?: Error) => setFailures((all) => ({ ...all, [dealId]: failure })),
  });
  const { sheet, show, landOn } = useSheet(titleRef);
  const waiting = deals.filter(awaitsAnswer);
  const held = deals.filter(({ hold }) => hold);
  const contestable = deals.filter(({ hold, contestable }) => !hold && contestable);
  const others = deals.filter(({ hold, contestable }) => !hold && !contestable);
  const focusItem = (dealId: string) => items.current.get(dealId)?.focus();
  // The button of the question may be gone when it closes: the focus goes to the deal.
  const itemRef = (dealId: string) => ({
    get current() {
      return items.current.get(dealId) ?? null;
    },
  });

  const list = (group: SettledDeal[]) => (
    <Card className="py-0">
      <ul className="divide-y px-4">
        {group.map((deal) => (
          <li key={deal.deal_id} className="space-y-3 py-4 text-sm wrap-anywhere">
            <div className="space-y-1">
              <h3
                ref={(element) => {
                  if (element) items.current.set(deal.deal_id, element);
                  else items.current.delete(deal.deal_id);
                }}
                tabIndex={-1}
                className="font-semibold"
              >
                {titleOf(deal)}
              </h3>
              {deal.customer_name && <p>{deal.customer_name}</p>}
            </div>
            <Situation deal={deal} />
            <Commission departureId={departureId} deal={deal} itemRef={itemRef(deal.deal_id)} {...failureOf(deal.deal_id)} />
            <Contest
              deal={deal}
              onContest={(button) => {
                setChosen(deal);
                show(button);
              }}
            />
          </li>
        ))}
      </ul>
    </Card>
  );

  if (deals.length === 0) return <p className="text-sm">Nenhum negócio ficou pendente com esta imobiliária.</p>;
  return (
    <>
      {waiting.length > 0 && (
        <Section title="Esperando você">
          <ul className="space-y-1">
            {waiting.map((deal) => (
              <li key={deal.deal_id}>
                <Button
                  variant="link"
                  className="h-auto min-h-11 px-0 text-left whitespace-normal wrap-anywhere md:min-h-0"
                  onClick={() => focusItem(deal.deal_id)}
                >
                  Comissão para responder: {nameOf(deal)}
                </Button>
              </li>
            ))}
          </ul>
        </Section>
      )}
      {held.length > 0 && (
        <Section title="Negócios retidos">
          {/* The same with only customers of the agency: what is held must not tell whose they are. */}
          <p className="text-sm">
            Estes negócios ficam retidos até terminarem ou até o prazo de cada um. Depois disso, só os clientes que você
            trouxe vão para a sua conta. Os clientes da imobiliária ficam com ela.
          </p>
          {isPaused && <p className="text-sm">{pausedHoldText}</p>}
          {list(held)}
        </Section>
      )}
      {contestable.length > 0 && (
        <Section title="Negócios encerrados pela imobiliária antes da sua saída">
          <p className="text-sm">
            Nos 30 dias antes da sua saída, a imobiliária marcou estes negócios como perdidos ou tirou de Documentação.
            Você pode contestar e pedir comissão.
          </p>
          {list(contestable)}
        </Section>
      )}
      {others.length > 0 && (
        <Section title="Comissão dos outros negócios">
          {list(others)}
        </Section>
      )}
      {chosen && (
        <ContestSheet
          key={chosen.deal_id}
          departureId={departureId}
          deal={chosen}
          sheet={sheet}
          onDone={() => {
            landOn(() => items.current.get(chosen.deal_id) ?? null);
            sheet.onOpenChange(false);
          }}
        />
      )}
    </>
  );
}

function Fact({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div>
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="font-medium">{children}</dd>
    </div>
  );
}

// Never why it ended, nor by whom.
function Situation({ deal: { hold, contestable } }: { deal: SettledDeal }) {
  if (contestable && !hold) {
    return (
      <p>
        {contestable.reason === "lost" ? "Marcado como perdido" : "Saiu de Documentação"} em {formatDay(contestable.on)}
      </p>
    );
  }
  if (!hold) return null;
  const on = hold.ended_on ? ` em ${formatDay(hold.ended_on)}` : "";
  const states = {
    in_progress: "Em andamento",
    closed: `Fechado${on}`,
    returned: `Devolvido${on}`,
    ended: `Retenção encerrada${on}`,
  };
  return (
    <dl className="grid gap-3 md:grid-cols-2">
      <Fact label="Situação">{states[hold.state]}</Fact>
      {hold.state === "in_progress" && (
        <Fact label="Prazo da retenção">Até o fim do dia {formatDay(hold.until)}</Fact>
      )}
    </dl>
  );
}

type CommissionProps = {
  departureId: string;
  deal: SettledDeal;
  itemRef: React.RefObject<HTMLElement | null>;
  failure: Error | undefined;
  setFailure: (failure?: Error) => void;
};

function Commission({ departureId, deal, itemRef, failure, setFailure }: CommissionProps) {
  const { answerCommission, reload } = useMyDepartureWrites(departureId);
  const [isPending, setPending] = useState(false);
  const waitForAnswer = useFocusWhenAnswered(Boolean(deal.commission?.answer), itemRef);
  const { commission } = deal;
  // Which commission the open question is about. When a read brings another, the question closes and the warning says so.
  const [asked, setAsked] = useState<string>();
  const [changes, setChanges] = useState(0);
  const alertRef = useRef<HTMLDivElement>(null);
  // The same function at every render: with a new one, React calls it again and the warning takes the focus from who types.
  const showAlert = useCallback((element: HTMLDivElement | null) => {
    alertRef.current = element;
    focusOnMount(element);
  }, []);
  if (asked !== undefined && asked !== commission?.id) {
    setAsked(undefined);
    setChanges(changes + 1);
  }
  const landing = {
    get current() {
      return alertRef.current ?? itemRef.current;
    },
  };
  if (!commission) {
    if (!deal.takes_commission) return null;
    return (
      <dl>
        <Fact label="Comissão">Comissão não combinada</Fact>
      </dl>
    );
  }
  const { id, value, answer, answered_on } = commission;
  const day = answered_on ? ` em ${formatDay(answered_on)}` : "";

  async function send(choice: "accepted" | "disagreed") {
    if (isPending) return;
    setPending(true);
    setFailure(undefined);
    setChanges(0);
    waitForAnswer(true);
    try {
      await answerCommission(deal.deal_id, { commission_id: id, answer: choice });
      toast.success("Resposta enviada.");
      await reload();
    } catch (error) {
      waitForAnswer(false);
      if (error instanceof Error) {
        // Said before the reading, which without network ends only when that comes back.
        setFailure(error);
        if (isUnconfirmed(error) || (error instanceof ApiError && [404, 409].includes(error.status))) void reload();
      }
    }
    setPending(false);
  }

  const button = (label: string, variant: "default" | "outline") => (
    <Button
      variant={variant}
      className="h-11 aria-disabled:opacity-50 md:h-9"
      aria-disabled={isPending}
      aria-label={`${label}: comissão de ${nameOf(deal)}`}
      onClick={(event) => {
        if (isPending) event.preventDefault();
      }}
    >
      {label}
    </Button>
  );
  return (
    <div className="space-y-3">
      {changes > 0 && (
        <div key={changes} ref={showAlert} tabIndex={-1}>
          <FormAlert>A comissão mudou. Confira e responda de novo.</FormAlert>
        </div>
      )}
      {failure && (
        <SaveFailure
          error={failure}
          staleText={failureText(failure)}
          unconfirmed={maybeDone(failure, "a resposta foi enviada", "confira se ela aparece aqui antes de repetir")}
        />
      )}
      <dl>
        <Fact label="Comissão">{commissionText(value)}</Fact>
      </dl>
      {answer && <p>{answer === "accepted" ? "Você aceitou" : "Você não concordou"}{day}.</p>}
      {!answer && (
        <>
          <p>A imobiliária registrou esta comissão.</p>
          <div className="flex flex-wrap gap-2">
            <ConfirmDialog
              key={`accept-${changes}`}
              onOpenChange={(open) => setAsked(open ? id : undefined)}
              trigger={button("Aceitar", "default")}
              title="Aceitar a comissão?"
              description={`No negócio de ${nameOf(deal)}: ${commissionText(value)}. O Imobflix só registra a resposta: não faz pagamento. A imobiliária vê a sua resposta.`}
              confirmLabel="Aceitar"
              destructive={false}
              onConfirm={() => void send("accepted")}
              headingRef={landing}
            />
            <ConfirmDialog
              key={`disagree-${changes}`}
              onOpenChange={(open) => setAsked(open ? id : undefined)}
              trigger={button("Não concordo", "outline")}
              title="Discordar da comissão?"
              description="A imobiliária vê a sua resposta. Isso não muda o prazo nem a retenção."
              confirmLabel="Não concordo"
              destructive={false}
              onConfirm={() => void send("disagreed")}
              headingRef={landing}
            />
          </div>
        </>
      )}
    </div>
  );
}

function Contest({ deal, onContest }: { deal: SettledDeal; onContest: (button: HTMLElement) => void }) {
  const { contest, contestable, hold } = deal;
  if (!contest) {
    if (hold?.state !== "in_progress" && !contestable) return null;
    const label = contestable && !hold ? "Contestar e pedir comissão" : "Contestar a retenção";
    return (
      <Button
        variant="outline"
        className="h-11 md:h-9"
        aria-label={`${label}: ${nameOf(deal)}`}
        onClick={({ currentTarget }) => onContest(currentTarget)}
      >
        {label}
      </Button>
    );
  }
  const { asked, answer, answered_on, contested_on, reason } = contest;
  const day = answered_on ? ` em ${formatDay(answered_on)}` : "";
  const answers = { kept: "manteve a retenção", accepted: "aceitou", refused: "recusou" };
  return (
    <div className="space-y-1">
      <p>
        {asked ? `Você pediu ${commissionText(asked)}` : "Você contestou"} em {formatDay(contested_on)}.
        {!answer && (asked || hold?.state === "in_progress") && " Esperando a imobiliária."}
      </p>
      <p className="whitespace-pre-line text-muted-foreground">{reason ?? reasonErased}</p>
      {answer && <p>A imobiliária {answers[answer]}{day}.</p>}
    </div>
  );
}
