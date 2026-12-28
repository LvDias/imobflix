"use client";

import { Lock } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { BackLink } from "@/components/shared/back-link";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorState } from "@/components/shared/error-state";
import { focusNext } from "@/components/shared/focus-next";
import { SheetPage, SheetsClosed } from "@/components/shared/form-sheet";
import { dropDoubt, lastingNotice } from "@/components/shared/lasting-notice";
import { notFoundText, pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { OpenAllButton, OpenBlocks, RecordRows, RowGroup } from "@/components/shared/record-rows";
import { shownTitle } from "@/components/shared/shown-element";
import { lossOf } from "@/components/shared/text-loss";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useHasContractTemplates } from "@/features/customers/shared/api/use-contract-templates";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { afterSending, openSheet, sayParticipantChanged, useLostParticipants } from "@/features/customers/shared/api/use-lost-participants";
import { useErasedRecord, useRefusal } from "@/components/shared/use-refused-record";
import { useStages, type Stage } from "@/features/customers/shared/api/use-stages";
import { formatDay } from "@/features/customers/shared/components/dates";
import { FollowUpsBlock } from "@/features/customers/shared/components/follow-ups-block";
import { FollowUpProvider } from "@/features/customers/shared/components/follow-ups";
import { cutPlace } from "@/features/customers/shared/components/visit-text";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import type { MergeSheetType } from "@/features/customers/shared/components/privacy-slots";
import type { DevelopmentSlots, PropertySlots } from "@/features/customers/shared/components/property-slots";
import { RefreshNotice, useIsWaitingForNetwork } from "@/features/customers/shared/components/refresh-notice";
import { isRental } from "@/features/customers/shared/components/history-text";
import { RecordSection, SectionJump } from "@/features/customers/shared/components/record-section";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { dealKey, useDeal, useDealWrites, type Deal } from "../api/use-deal";
import { dealsPath, useBackToDeals } from "./back-to-deals";
import { ChecklistSection } from "./checklist-section";
import { DealActions, type EndingSheetType } from "./deal-actions";
import { DealDetails } from "./deal-details";
import { DealHoldNotice } from "./deal-hold-notice";
import { DescriptionSection, type AskFirst } from "./description-section";
import { useFailureReport } from "./failure-report";
import { DuplicateNotice } from "./duplicate-notice";
import { FilesSection } from "./files-section";
import { LeadsSection } from "./leads-section";
import { isNearClosing } from "./missing";
import { MissingSection } from "./missing-section";
import { PartiesSection } from "./parties-section";
import { PeopleSection } from "./people-section";
import { PropertySection, type PropertyField } from "./property-section";
import { ProposalsSection } from "./proposals-section";
import { TemplatesSection } from "./templates-section";
import { TimelineSection } from "./timeline-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";

const mainPartyOf = ({ parties }: Deal) => parties.find(({ is_main }) => is_main) ?? parties[0];
const focusTitle = () => shownTitle()?.focus();

export function DealPage({
  id,
  EndingSheet,
  MergeSheet,
  property,
  development,
}: {
  id: string;
  EndingSheet?: EndingSheetType;
  MergeSheet?: MergeSheetType;
  property?: PropertySlots;
  development?: DevelopmentSlots;
}) {
  const query = useDeal(id);
  const isWaiting = useIsWaitingForNetwork(query.isPaused);
  const stages = useStages();
  const askFirst: AskFirst = useRef(null);
  const descriptionRef = useRef<HTMLFormElement>(null);
  const refusal = useRefusal(id, query);
  const deal = refusal ? undefined : query.data;
  useErasedRecord(dealKey(id), Boolean(deal), refusal);
  const [closedSheets, setClosedSheets] = useState(0);
  const [erasedDescriptions, setErasedDescriptions] = useState(0);
  useLostParticipants(deal, query.dataUpdatedAt, ({ isDescriptionErased }) => {
    const sheet = openSheet(id);
    // The field starts with what was saved, and that is gone now.
    const description = isDescriptionErased ? descriptionRef.current : null;
    if (!sheet && !description) return;
    if (description) {
      setErasedDescriptions((count) => count + 1);
      requestAnimationFrame(() => {
        focusNext(null, shownTitle());
      });
    }
    const lostDescription = description?.matches("[data-typed]") ? description : undefined;
    if (!sheet) return sayParticipantChanged(id, lossOf([lostDescription]));
    afterSending(id, (_, typed) => {
      setClosedSheets((count) => count + 1);
      sayParticipantChanged(id, lossOf([typed, lostDescription]));
    });
  });
  const refusedTitle = refusal === "gone" ? "Não encontramos este negócio" : pageForbidden.title;
  const customer = deal && mainPartyOf(deal)?.name;
  const stage = stages.data?.find(({ id }) => id === deal?.stage_id);

  function retry() {
    focusTitle();
    void query.refetch();
  }

  return (
    <SheetPage value={id}>
      <SheetsClosed value={closedSheets}>
        <div className="space-y-6">
          <PageHeader
            title={refusal ? refusedTitle : (customer ?? "Negócio")}
            description={
              refusal
                ? refusal === "gone"
                  ? "Ele pode ter sido removido."
                  : "Você não tem permissão para ver este negócio."
                : deal && (deal.property_title || "Imóvel não informado")
            }
            before={<BackLink href={deal && isRental(deal) ? `${dealsPath}?funil=aluguel` : dealsPath}>Negócios</BackLink>}
            details={deal && <DealDetails deal={deal} customer={mainPartyOf(deal)} stage={stage} />}
            actions={
              deal &&
              stage &&
              stages.data && (
                <DealActions
                  deal={deal}
                  customer={customer ?? ""}
                  stage={stage}
                  stages={stages.data.filter((other) => isRental(other) === isRental(stage))}
                  EndingSheet={EndingSheet}
                  askFirst={askFirst}
                />
              )
            }
          />
          {refusal && (
            <Button asChild className="h-11 md:h-9">
              <Link href={dealsPath}>Ver negócios</Link>
            </Button>
          )}
          {!deal && !refusal && query.isError && (
            <ErrorState
              description="Não foi possível carregar este negócio."
              retrying={query.isFetching}
              onRetry={retry}
            />
          )}
          {deal && <RefreshNotice query={query} onRetry={retry} />}
          {deal && stages.isLoadingError && (
            <LoadFailure
              retrying={stages.isFetching}
              onRetry={() => {
                focusTitle();
                void stages.refetch();
              }}
            >
              Não foi possível carregar as etapas.
            </LoadFailure>
          )}
          {query.isPending &&
          !refusal &&
          (query.isPaused && !isWaiting ? <RefreshNotice query={query} onRetry={retry} /> : <LoadingRows rows={8} />)}
          {deal && (
            <OpenDeal
              deal={deal}
              stages={stages.data}
              MergeSheet={MergeSheet}
              property={property}
              development={development}
              askFirst={askFirst}
              descriptionRef={descriptionRef}
              erasedDescriptions={erasedDescriptions}
            />
          )}
        </div>
      </SheetsClosed>
    </SheetPage>
  );
}

function OpenDeal({
  deal,
  stages,
  MergeSheet,
  property,
  development,
  askFirst,
  descriptionRef,
  erasedDescriptions,
}: {
  deal: Deal;
  stages: Stage[] | undefined;
  MergeSheet?: MergeSheetType;
  property?: PropertySlots;
  development?: DevelopmentSlots;
  askFirst: AskFirst;
  descriptionRef: React.RefObject<HTMLFormElement | null>;
  erasedDescriptions: number;
}) {
  const source = useFollowUpSource();
  const canSeeDocuments = useCanSeeDocuments();
  const hasProposals = useCurrentUser().data?.proposals_enabled;
  const hasTemplates = useHasContractTemplates();
  const propertyRef = useRef<HTMLHeadingElement>(null);
  const partiesRef = useRef<HTMLHeadingElement>(null);
  const propertySheet = useSheet(propertyRef);
  const newParty = useSheet(partiesRef);
  const [first, setFirst] = useState<PropertyField>();
  const main = mainPartyOf(deal);
  const { closed_on, id, linked_property: linked, property_title } = deal;
  const rental = isRental(deal);
  const missing = rental ? undefined : deal.missing;

  function editProperty(opener: HTMLElement, field?: PropertyField) {
    setFirst(field);
    propertySheet.show(opener);
  }

  const sections = {
    proposals: { id: "propostas", title: "Propostas" },
    missing: { id: "falta-para-fechar", title: "Falta para fechar" },
    followUps: { id: "proxima-acao", title: "Próxima ação" },
    timeline: { id: "historico", title: "Comentários e histórico" },
    property: { id: "imovel", title: "Imóvel e valores" },
    parties: { id: "participantes", title: "Participantes" },
    checklist: { id: "checklist", title: "Checklist" },
    files: { id: "arquivos", title: "Arquivos" },
    templates: { id: "contratos", title: "Contratos e autorizações" },
    description: { id: "descricao", title: "Descrição" },
    people: { id: "responsaveis", title: "Responsáveis e data" },
    leads: { id: "interesse", title: "Dados do interesse" },
    // Not the name of the button inside: two buttons with one name confuse who hears them.
    removal: { id: "remover", title: "Remoção do negócio" },
  };
  const shown = Object.entries(sections).filter(
    ([name]) =>
      (name !== "missing" || missing) &&
      (name !== "files" || canSeeDocuments) &&
      (name !== "templates" || hasTemplates) &&
      (name !== "proposals" || hasProposals),
  );

  return (
    <FollowUpProvider
      source={source}
      fixed={{ contact: main && { id: main.contact_id, name: main.name }, deal: { id, property_title } }}
      visitAt={{
        action: cutPlace(property_title ?? ""),
        visit: linked && !linked.is_removed && !linked.is_leaving ? { property_id: linked.id, property_code: linked.code } : {},
      }}
      PropertySearch={property?.Search}
    >
      {closed_on && (
        <Alert role="note">
          <Lock aria-hidden />
          <AlertDescription className="text-foreground">
            {rental ? "Negócio marcado como alugado" : "Negócio fechado"} em {formatDay(closed_on)}. Imóvel, valores e participantes estão bloqueados.
          </AlertDescription>
        </Alert>
      )}
      <DealHoldNotice deal={deal} askFirst={askFirst} />
      {deal.possible_duplicate && main?.whatsapp && (
        <DuplicateNotice dealId={id} customer={{ ...main, whatsapp: main.whatsapp }} MergeSheet={MergeSheet} />
      )}
      <SectionJump sections={shown.map(([, section]) => section)} />
      <RecordRows placesButton>
        <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_320px] xl:grid-cols-[minmax(0,1fr)_400px] lg:items-start">
          <div className="min-w-0 space-y-6">
            {hasProposals && (
              <OpenBlocks>
                <ProposalsSection {...sections.proposals} deal={deal} />
              </OpenBlocks>
            )}
            {missing && (
              <MissingSection
                {...sections.missing}
                missing={missing}
                parties={deal.parties}
                near={isNearClosing(stages, deal.stage_id)}
                onShowParties={() => partiesRef.current?.focus()}
                onSolve={(field, opener) => {
                  if (field === "buyer") newParty.show(opener);
                  else if (field !== "closed_on") editProperty(opener, field === "value_cents" ? "value" : field);
                }}
              />
            )}
            <OpenBlocks>
              <FollowUpsBlock {...sections.followUps} place={{ deal_id: id }} />
              <TimelineSection {...sections.timeline} deal={deal} />
            </OpenBlocks>
          </div>
          <div className="min-w-0 space-y-6">
            <OpenAllButton />
            <RowGroup>
              <PropertySection
                {...sections.property}
                deal={deal}
                control={propertySheet}
                first={first}
                headingRef={propertyRef}
                slots={property}
                developmentSlots={development}
                onEdit={editProperty}
              />
              <PartiesSection {...sections.parties} deal={deal} adding={newParty} headingRef={partiesRef} />
              <ChecklistSection {...sections.checklist} dealId={id} />
              <FilesSection {...sections.files} deal={deal} />
              {hasTemplates && <TemplatesSection {...sections.templates} deal={deal} />}
            </RowGroup>
            <RowGroup>
              <DescriptionSection
                key={erasedDescriptions}
                {...sections.description}
                deal={deal}
                askFirst={askFirst}
                formRef={descriptionRef}
              />
              <PeopleSection {...sections.people} deal={deal} />
              <LeadsSection {...sections.leads} deal={deal} slots={property} propertyRef={propertyRef} />
              <RemovalSection {...sections.removal} deal={deal} />
            </RowGroup>
          </div>
        </div>
      </RecordRows>
    </FollowUpProvider>
  );
}

function RemovalSection({ deal, ...section }: { id: string; title: string; deal: Deal }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { reload, remove, forget } = useDealWrites(deal.id);
  const report = useFailureReport(deal.id);
  const { leave } = useBackToDeals();
  const [removing, setRemoving] = useState(false);

  async function confirmRemoval() {
    const finish = (wasThere: boolean) => {
      forget();
      dropDoubt(deal.id);
      if (wasThere) toast.success("Negócio removido.");
      else toast.warning(notFoundText("este negócio"), lastingNotice);
      leave();
    };
    setRemoving(true);
    try {
      await remove();
    } catch (error) {
      if (!(error instanceof ApiError && error.status === 404)) {
        let isGone = false;
        await report(error, { what: "o negócio foi removido", saysIt: (read) => (isGone = read === "gone") });
        if (isGone) finish(false);
        else setRemoving(false);
        return;
      }
      // The page finds out too, and keeps nothing of the deal for whoever comes back to it.
      await reload().catch(() => {});
      return finish(false);
    }
    finish(true);
  }

  return (
    <RecordSection {...section} headingRef={headingRef}>
      {deal.closed_on ? (
        <p className="text-sm text-muted-foreground">Para remover, reabra o negócio antes.</p>
      ) : (
        <ConfirmDialog
          trigger={
            <Button
              variant="outline"
              className="h-11 w-fit text-destructive aria-disabled:opacity-50 md:h-9"
              aria-disabled={removing}
              onClick={(event) => {
                if (removing) event.preventDefault();
              }}
            >
              {removing ? "Removendo…" : "Remover negócio"}
            </Button>
          }
          title="Remover este negócio?"
          description="O cartão sai do quadro, com o histórico, o checklist e os arquivos dele. Não dá para desfazer. Os clientes continuam cadastrados."
          confirmLabel="Remover negócio"
          onConfirm={() => void confirmRemoval()}
          headingRef={headingRef}
        />
      )}
    </RecordSection>
  );
}
