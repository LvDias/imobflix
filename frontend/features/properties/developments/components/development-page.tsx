"use client";

import { CircleAlert } from "lucide-react";
import Link from "next/link";
import { flushSync } from "react-dom";
import { BackLink } from "@/components/shared/back-link";
import { ErrorState } from "@/components/shared/error-state";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { pageForbidden } from "@/components/shared/messages";
import { SheetPage } from "@/components/shared/form-sheet";
import { PageHeader } from "@/components/shared/page-header";
import { RecordRows, RowGroup } from "@/components/shared/record-rows";
import { SectionJump } from "@/components/shared/record-section";
import { shownElement, shownTitle } from "@/components/shared/shown-element";
import { StatusBadge } from "@/components/shared/status-badge";
import { useErasedRecord, useRefusal } from "@/components/shared/use-refused-record";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCurrentUser } from "@/lib/session";
import { useForgetRefused } from "../../record/api/use-forget-refused";
import { MissingSection } from "../../record/components/missing-section";
import { AlbumSection } from "../../record/components/photos-section";
import { useEditors } from "../../record/components/use-editors";
import { usePropertyPermissions } from "../../shared/api/use-properties";
import { formatPlace } from "../../shared/format";
import { developmentAlbum } from "../api/albums";
import { developmentKey, useDevelopment, type Development } from "../api/use-developments";
import { lowestPriceText, worksText } from "../format";
import { DataSection } from "./data-section";
import type { DevelopmentDealSlots, DevelopmentFilesSlot } from "./deal-slots";
import { expiredList } from "../expired-list";
import { FloorPlansSection, usePlanEditor, type SendSlots } from "./floor-plans-section";
import { HistorySection } from "./history-section";
import { LocationSection } from "./location-section";
import { usePriceListEditor } from "./price-list-form";
import { RemovalSection } from "./removal-section";
import { DescriptionSection, NotesSection } from "./text-sections";
import { UnitsSection } from "./units-section";

const sections = {
  missing: { id: "falta-preencher", title: "Falta preencher" },
  plans: { id: "plantas", title: "Plantas e preços" },
  units: { id: "unidades", title: "Unidades" },
  photos: { id: "imagens", title: "Imagens" },
  files: { id: "arquivos", title: "Arquivos" },
  data: { id: "dados", title: "Dados do empreendimento" },
  location: { id: "localizacao", title: "Localização" },
  description: { id: "descricao", title: "Descrição" },
  notes: { id: "anotacoes", title: "Anotações internas" },
  deals: { id: "negocios", title: "Negócios" },
  history: { id: "historico", title: "Histórico" },
  removal: { id: "remover", title: "Remover empreendimento" },
};
type SectionName = keyof typeof sections;
type MissingField = Development["missing"][number];

// "Plantas" opens a sheet of its own, and the registration has a notice of its own above.
const missingFields: Partial<Record<MissingField, { label: string; section: SectionName; field: string }>> = {
  works: { label: "Obra", section: "data", field: "works" },
  delivery: { label: "Entrega", section: "data", field: "delivery" },
  address: { label: "CEP e número", section: "location", field: "zip_code" },
  photos: { label: "Imagens", section: "photos", field: "" },
  description: { label: "Descrição", section: "description", field: "text" },
};

export function DevelopmentPage({
  id,
  deals,
  send,
  files,
}: {
  id: string;
  deals?: DevelopmentDealSlots;
  send?: SendSlots;
  files?: DevelopmentFilesSlot;
}) {
  const query = useDevelopment(id);
  const refusal = useRefusal(id, query);
  const development = refusal ? undefined : query.data;
  const CreateDeal = deals?.Create;
  // Before the next one, which empties the record: the notices leave only when there was something read.
  useForgetRefused(developmentKey(id), refusal);
  useErasedRecord(developmentKey(id), Boolean(development), refusal);
  const refused = refusal && {
    title: refusal === "gone" ? "Não encontramos este empreendimento" : pageForbidden.title,
    description:
      refusal === "gone" ? "Ele pode ter sido removido." : "Você não tem permissão para ver este empreendimento.",
  };

  function retry() {
    shownTitle()?.focus();
    void query.refetch();
  }

  return (
    <SheetPage value={id}>
      <div className="space-y-6">
        <PageHeader
          title={refused ? refused.title : (development?.name ?? "Empreendimento")}
          description={refused?.description}
          before={<BackLink href="/imoveis/empreendimentos">Empreendimentos</BackLink>}
          details={development && <Details development={development} />}
          actions={development && CreateDeal && <CreateDeal development={development} />}
        />
        {refused && (
          <Button asChild className="h-11 md:h-9">
            <Link href="/imoveis/empreendimentos">Ver empreendimentos</Link>
          </Button>
        )}
        {!development && !refused && query.isError && (
          <ErrorState
            description="Não foi possível carregar este empreendimento."
            retrying={query.isFetching}
            onRetry={retry}
          />
        )}
        {development && query.isRefetchError && (
          <LoadFailure retrying={query.isFetching} onRetry={retry}>
            Não foi possível atualizar.
          </LoadFailure>
        )}
        {!development && query.isPending && <LoadingRows rows={8} />}
        {development && <Sections development={development} deals={deals} send={send} files={files} />}
      </div>
    </SheetPage>
  );
}

function Details({ development }: { development: Development }) {
  const works = worksText(development);
  return (
    <div className="space-y-1">
      <p className="text-sm text-muted-foreground wrap-anywhere">
        {development.developer.name} · {formatPlace(development)}
      </p>
      {works && <p className="text-sm tabular-nums">{works}</p>}
      <p className="flex flex-wrap items-center gap-2 text-xl font-semibold tabular-nums">
        {lowestPriceText(development)}
        {development.price_list?.state === "expired" && typeof development.lowest_price_cents === "number" && (
          <StatusBadge status={expiredList} />
        )}
      </p>
    </div>
  );
}

function Sections({
  development,
  deals,
  send,
  files: Files,
}: {
  development: Development;
  deals: DevelopmentDealSlots | undefined;
  send: SendSlots | undefined;
  files: DevelopmentFilesSlot | undefined;
}) {
  const { canWrite } = usePropertyPermissions();
  const { data: user } = useCurrentUser();
  const Deals = deals?.Section;
  const seesDeals = Boolean(Deals && user?.workspace?.permissions.includes("customer:read"));
  const hasUnits = Boolean(user?.development_units_enabled);
  const editorOf = useEditors();
  const { can_manage, id, is_delivery_overdue, missing: fields, zip_code } = development;

  const planEditor = usePlanEditor(sections.plans.id);
  const listEditor = usePriceListEditor(sections.plans.id);
  // The prices are of the plans: the first plan comes before the first list.
  const canPrice = canWrite && development.floor_plans.length > 0;

  function fill(name: MissingField, opener: HTMLElement) {
    const place = missingFields[name];
    if (!place) return;
    // These are not in a sheet: the button that chooses them takes the focus.
    if (name === "photos") {
      // The closed row has to be open before a button of it can take the focus.
      flushSync(() => shownElement(`#${sections.photos.id}`)?.focus());
      return shownElement("[data-add-photos]")?.focus();
    }
    const field = name === "address" && zip_code ? "number" : place.field;
    editorOf(sections[place.section].id).show(opener, field);
  }
  const missing = (Object.keys(missingFields) as MissingField[]).flatMap((name) => {
    const label = missingFields[name]?.label;
    return label && fields.includes(name) ? [{ name, label, solve: (opener: HTMLElement) => fill(name, opener) }] : [];
  });
  if (fields.includes("price_list") && canPrice) {
    missing.unshift({ name: "price_list", label: "Tabela de preços", solve: (opener) => listEditor.show(opener) });
  }
  if (fields.includes("floor_plans")) {
    missing.unshift({ name: "floor_plans", label: "Plantas", solve: (opener) => planEditor.show(opener) });
  }
  const hasMissing = canWrite && missing.length > 0;
  const editable = (name: SectionName) => ({ ...sections[name], development, editor: editorOf(sections[name].id) });
  const shown = (["plans", "units", "photos", "files", "data", "location", "description", "notes", "deals", "history", "removal"] as const).filter(
    (name) =>
      (name !== "units" || hasUnits) &&
      (name !== "files" || Files) &&
      (name !== "notes" || canWrite) &&
      (name !== "deals" || seesDeals) &&
      (name !== "removal" || can_manage),
  );

  return (
    <>
      {canWrite && fields.includes("registration") && (
        <HeaderNotice action="Preencher" onAction={(opener) => editorOf(sections.data.id).show(opener, "registration_number")}>
          Falta o registro de incorporação. Confirme com a construtora antes de oferecer.
        </HeaderNotice>
      )}
      {canWrite && is_delivery_overdue && (
        <HeaderNotice action="Mudar entrega" onAction={(opener) => fill("delivery", opener)}>
          A entrega prevista já passou. Confirme com a construtora.
        </HeaderNotice>
      )}
      <SectionJump sections={[...(hasMissing ? [sections.missing] : []), ...shown.map((name) => sections[name])]} />
      {hasMissing && <MissingSection {...sections.missing} missing={missing} what="o empreendimento" />}
      <FloorPlansSection {...sections.plans} development={development} editor={planEditor} listEditor={listEditor} CreateDeal={deals?.Create} send={send} />
      {hasUnits && <UnitsSection {...sections.units} development={development} />}
      <RecordRows>
        <RowGroup title="O empreendimento">
          <AlbumSection {...sections.photos} album={developmentAlbum(development)} canWrite={canWrite} />
          {Files && <Files {...sections.files} development={development} />}
          <DataSection {...editable("data")} />
          <LocationSection {...editable("location")} />
          <DescriptionSection {...editable("description")} />
        </RowGroup>
        <RowGroup title="Acompanhamento">
          {canWrite && <NotesSection {...editable("notes")} />}
          {seesDeals && Deals && <Deals {...sections.deals} development={development} />}
          <HistorySection {...sections.history} developmentId={id} />
        </RowGroup>
      </RecordRows>
      {can_manage && <RemovalSection {...sections.removal} development={development} />}
    </>
  );
}

function HeaderNotice({
  action,
  onAction,
  children,
}: {
  action: string;
  onAction: (opener: HTMLElement) => void;
  children: React.ReactNode;
}) {
  return (
    <Alert role="note">
      <CircleAlert aria-hidden />
      <AlertDescription className="text-foreground">
        <p>{children}</p>
        <Button variant="outline" className="mt-2 h-11 w-fit md:h-9" onClick={(event) => onAction(event.currentTarget)}>
          {action}
        </Button>
      </AlertDescription>
    </Alert>
  );
}
