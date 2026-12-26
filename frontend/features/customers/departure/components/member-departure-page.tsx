"use client";

import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { SaveFailure } from "@/components/shared/save-failure";
import { BackLink } from "@/components/shared/settings-back-link";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { ApiError } from "@/lib/api/client";
import {
  useMemberDeparture,
  useMemberDepartureWrites,
  type MemberDeparture,
  type SettledDeal,
} from "../api/use-record";
import { CommissionSheet } from "./commission-sheet";
import { DepartedProperties } from "./departed-properties";
import { dealName } from "./departure-texts";
import { FoldedSection } from "./folded-section";
import { Section } from "./held-deals";
import { useSeesDepartures } from "./member-departures-page";
import { commissionState, commissionText, reasonErased } from "./record-texts";
import { titleRef } from "./title-ref";
import { useFocusWhenAnswered } from "./use-focus-when-answered";

const nameOf = (deal: SettledDeal) => deal.customer_name ?? dealName(deal.property_title);
const isHeld = ({ hold }: SettledDeal) => hold?.state === "in_progress";
// Said by the server, so that Início and Quem saiu count the same ones.
const waitsForAgency = ({ in_agency }: SettledDeal) => Boolean(in_agency?.waits_for_agency);
const lacksAssignee = ({ in_agency }: SettledDeal) => Boolean(in_agency && !in_agency.has_assignee);

function closedText(deals: SettledDeal[]) {
  const alone = deals.filter(lacksAssignee).length;
  return `${deals.length} ${deals.length === 1 ? "negócio" : "negócios"}${alone > 0 ? ` · ${alone} sem responsável` : ""}`;
}

export function MemberDeparturePage({ id }: { id: string }) {
  const allowed = useSeesDepartures();
  const query = useMemberDeparture(id, allowed);
  const status = query.error instanceof ApiError ? query.error.status : undefined;
  const forbidden = !allowed || status === 403;
  const data = forbidden || status === 404 ? undefined : query.data;
  const who = data?.data.member_name ?? "o corretor";
  const { canRead, seesOnlySome } = usePropertyAccess();
  const seesWithoutCaptor = canRead && !seesOnlySome;
  return (
    <div className="space-y-6">
      <PageHeader
        title={data ? `Saída de ${data.data.member_name ?? "corretor"}` : "Saída da imobiliária"}
        description={data && leftText(data.data)}
        before={<BackLink href="/configuracoes/membros/saidas">Quem saiu</BackLink>}
      />
      {forbidden && <ErrorState {...pageForbidden} />}
      {!forbidden && query.isPending && <LoadingRows rows={6} />}
      {!forbidden && status === 404 && (
        <ErrorState title="Saída não encontrada" description="Confira o endereço ou volte para Quem saiu." />
      )}
      {!forbidden && query.isError && !query.data && status !== 404 && (
        <ErrorState
          description="Não foi possível carregar esta saída."
          retrying={query.isFetching}
          onRetry={() => {
            titleRef.current?.focus();
            void query.refetch();
          }}
        />
      )}
      {data && (
        <Deals departureId={id} deals={data.deals} who={who}>
          <Section title={`Clientes que ${who} trouxe`}>
            <p className="text-sm">Entregues ao corretor em {formatDay(data.data.left_on)}.</p>
          </Section>
          {(data.properties.length > 0 || seesWithoutCaptor) && (
            <Section title="Imóveis">
              {data.properties.length > 0 && (
                <>
                  <p className="text-sm">Imóveis que {who} captou como corretor:</p>
                  <DepartedProperties properties={data.properties} left="saiu da imobiliária" />
                  {/* Always, and never which one is missing: the agency does not learn how the copy goes. */}
                  <p className="text-sm">
                    Quando um imóvel sai da imobiliária, ele some das telas. Os dados dele ficam guardados até a cópia
                    para o corretor ser feita e o prazo da imobiliária acabar.
                  </p>
                </>
              )}
              {seesWithoutCaptor && (
                <Link
                  href="/imoveis?captador=ninguem&situacao=todas"
                  className="inline-flex min-h-11 items-center text-sm text-primary underline md:min-h-0"
                >
                  Ver imóveis sem captador
                </Link>
              )}
            </Section>
          )}
          {data.deals.some(lacksAssignee) && (
            <Section title="Sem responsável">
              <p className="text-sm">Os negócios que ficaram sem responsável precisam de alguém.</p>
              <Link
                href="/negocios?responsavel=ninguem"
                className="inline-flex min-h-11 items-center text-sm text-primary underline md:min-h-0"
              >
                Ver negócios sem responsável
              </Link>
            </Section>
          )}
        </Deals>
      )}
    </div>
  );
}

function leftText({ left_on, was_removed, ended_by_name }: MemberDeparture) {
  const by = was_removed ? (ended_by_name ? `Removido por ${ended_by_name}` : "Removido pela imobiliária") : "Por conta própria";
  return `Saiu em ${formatDay(left_on)}. ${by}.`;
}

// What waits for the agency comes before everything else of the page, which is in `children`.
function Deals({
  departureId,
  deals,
  who,
  children,
}: {
  departureId: string;
  deals: SettledDeal[];
  who: string;
  children: React.ReactNode;
}) {
  const items = useRef(new Map<string, HTMLElement>());
  const [chosen, setChosen] = useState<SettledDeal>();
  // Kept here because a read can take the deal to another group, which mounts its row again.
  const [failures, setFailures] = useState<Record<string, Error | undefined>>({});
  const failureOf = (dealId: string) => ({
    failure: failures[dealId],
    setFailure: (failure?: Error) => setFailures((all) => ({ ...all, [dealId]: failure })),
  });
  const { sheet, show, landOn } = useSheet(titleRef);
  // The button of the question may be gone when it closes: the focus goes to the deal.
  const itemRef = (dealId?: string) => ({
    get current() {
      return items.current.get(dealId ?? "") ?? null;
    },
  });

  // What was just answered may go to a closed group, which opens: there are the answer, the refusal and the focus.
  const [touched, setTouched] = useState<string[]>([]);
  const [toggled, setToggled] = useState<Record<string, boolean>>({});
  const touch = (dealId: string) => {
    setTouched((all) => [...all, dealId]);
    setToggled((all) => Object.fromEntries(Object.entries(all).filter(([, isOpen]) => isOpen)));
  };
  // Kept here for the same reason as the failures.
  const [answering, setAnswering] = useState<string>();
  const waitForAnswer = useFocusWhenAnswered(
    deals.some(({ deal_id, contest }) => deal_id === answering && contest?.answer),
    itemRef(answering),
  );

  // Each deal in one group only.
  const rest = deals.filter((deal) => !waitsForAgency(deal));
  const groups = [
    { title: "Esperam por você", isFirst: true, deals: deals.filter(waitsForAgency) },
    { title: "Negócios retidos", deals: rest.filter(isHeld) },
    { title: "Outros negócios da imobiliária", isOver: true, deals: rest.filter((deal) => !isHeld(deal) && !deal.has_left) },
    { title: "Negócios que saíram com o corretor", isOver: true, deals: rest.filter((deal) => !isHeld(deal) && deal.has_left) },
  ].filter((group) => group.deals.length > 0);

  const showGroup = (group: (typeof groups)[number]) => (
    <DealGroup
      key={group.title}
      {...group}
      isOpen={toggled[group.title] ?? group.deals.some(({ deal_id }) => touched.includes(deal_id))}
      onToggle={(isOpen) => setToggled((all) => ({ ...all, [group.title]: isOpen }))}
    >
      <Card className="py-0">
        <ul className="divide-y px-4">
          {group.deals.map((deal) => (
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
                  {dealName(deal.property_title)}
                </h3>
                {deal.customer_name && <p>{deal.customer_name}</p>}
                {deal.hold && isHeld(deal) && <p>Retido até o fim do dia {formatDay(deal.hold.until)}</p>}
                {lacksAssignee(deal) && <p>Sem responsável</p>}
                {deal.in_agency?.can_open && (
                  <Link
                    href={`/negocios/${deal.deal_id}`}
                    aria-label={`Ver negócio de ${nameOf(deal)}`}
                    className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
                  >
                    Ver negócio
                  </Link>
                )}
              </div>
              <Commission
                deal={deal}
                who={who}
                onRecord={(button) => {
                  touch(deal.deal_id);
                  setChosen(deal);
                  show(button);
                }}
              />
              <Contest
                departureId={departureId}
                deal={deal}
                who={who}
                itemRef={itemRef(deal.deal_id)}
                onSend={() => {
                  touch(deal.deal_id);
                  setAnswering(deal.deal_id);
                  waitForAnswer(true);
                }}
                // Not the wait of another deal, answered after this one.
                onRefused={() => setAnswering((current) => (current === deal.deal_id ? undefined : current))}
                {...failureOf(deal.deal_id)}
              />
            </li>
          ))}
        </ul>
      </Card>
    </DealGroup>
  );

  return (
    <>
      {groups.filter(({ isFirst }) => isFirst).map(showGroup)}
      {children}
      {groups.filter(({ isFirst }) => !isFirst).map(showGroup)}
      {chosen && (
        <CommissionSheet
          key={chosen.deal_id}
          departureId={departureId}
          deal={chosen}
          who={who}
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

function DealGroup({
  title,
  deals,
  isOver,
  isOpen,
  onToggle,
  children,
}: {
  title: string;
  deals: SettledDeal[];
  isOver?: boolean;
  isOpen: boolean;
  onToggle: (isOpen: boolean) => void;
  children: React.ReactNode;
}) {
  if (!isOver) return <Section title={title}>{children}</Section>;
  return <FoldedSection {...{ title, isOpen, onToggle, children }} summary={closedText(deals)} />;
}

function Commission({ deal, who, onRecord }: { deal: SettledDeal; who: string; onRecord: (button: HTMLElement) => void }) {
  const { commission, takes_commission } = deal;
  if (!commission && !takes_commission) return null;
  const label = commission ? "Alterar comissão" : "Registrar comissão";
  return (
    <div className="space-y-3">
      <dl>
        <dt className="text-muted-foreground">Comissão</dt>
        <dd className="font-medium">{commissionState(deal, who)}</dd>
      </dl>
      {takes_commission && commission?.answer !== "accepted" && (
        <Button
          variant="outline"
          className="h-11 md:h-9"
          aria-label={`${label}: ${nameOf(deal)}`}
          onClick={({ currentTarget }) => onRecord(currentTarget)}
        >
          {label}
        </Button>
      )}
    </div>
  );
}

type Answer = "kept" | "accepted" | "refused";

function Contest({
  departureId,
  deal,
  who,
  itemRef,
  onSend,
  onRefused,
  failure,
  setFailure,
}: {
  departureId: string;
  deal: SettledDeal;
  who: string;
  itemRef: React.RefObject<HTMLElement | null>;
  onSend: () => void;
  onRefused: () => void;
  failure: Error | undefined;
  setFailure: (failure?: Error) => void;
}) {
  const { answerContest, reload } = useMemberDepartureWrites(departureId);
  const [isPending, setPending] = useState(false);
  const { contest } = deal;
  if (!contest) return null;
  const { asked, answer, answered_on, contested_on, reason } = contest;

  async function send(choice: Answer) {
    if (isPending) return;
    setPending(true);
    setFailure(undefined);
    onSend();
    try {
      await answerContest(deal.deal_id, { answer: choice });
      toast.success("Resposta enviada.");
      await reload();
    } catch (error) {
      onRefused();
      if (error instanceof Error) {
        // Said before the reading, which without network ends only when that comes back.
        setFailure(error);
        if (isUnconfirmed(error) || (error instanceof ApiError && [404, 409].includes(error.status))) void reload();
      }
    }
    setPending(false);
  }

  const seen = `${who} vê a sua resposta.`;
  const question = (choice: Answer, label: string, title: string, description: string) => (
    <ConfirmDialog
      trigger={
        <Button
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={isPending}
          aria-label={`${label}: ${nameOf(deal)}`}
          onClick={(event) => {
            if (isPending) event.preventDefault();
          }}
        >
          {label}
        </Button>
      }
      title={title}
      description={description}
      confirmLabel={label}
      destructive={false}
      onConfirm={() => void send(choice)}
      headingRef={itemRef}
    />
  );
  const answers = { kept: "manteve a retenção", accepted: "aceitou a comissão", refused: "recusou" };
  return (
    <div className="space-y-2">
      {failure && (
        <SaveFailure
          error={failure}
          staleText={failureText(failure)}
          unconfirmed={maybeDone(failure, "a resposta foi enviada", "confira se ela aparece aqui antes de repetir")}
        />
      )}
      <p>
        {who} contestou em {formatDay(contested_on)}
        {asked && ` e pediu ${commissionText(asked)}`}.
      </p>
      <p className="whitespace-pre-line text-muted-foreground">{reason ?? reasonErased}</p>
      {answer && (
        <p>
          A imobiliária {answers[answer]}
          {answered_on && ` em ${formatDay(answered_on)}`}.
        </p>
      )}
      {!answer && isHeld(deal) && (
        <>
          <p>Para entregar o negócio ao corretor, abra o negócio e use “Liberar”.</p>
          {question("kept", "Manter retido", "Manter o negócio retido?", `O prazo não muda. ${seen}`)}
        </>
      )}
      {!answer && asked && !isHeld(deal) && (
        <div className="flex flex-wrap gap-2">
          {question(
            "accepted",
            "Aceitar comissão",
            "Aceitar a comissão pedida?",
            `No negócio de ${nameOf(deal)}: ${commissionText(asked)}. O Imobflix só registra a resposta: não faz pagamento. ${seen}`,
          )}
          {question("refused", "Recusar", "Recusar a comissão pedida?", seen)}
        </div>
      )}
    </div>
  );
}
