"use client";

import { Bath, BedDouble, Car, Info, Ruler, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { useCallback, useEffect, useState } from "react";
import { BackLink } from "@/components/shared/back-link";
import { CopyButton } from "@/components/shared/copy-button";
import { ErrorState } from "@/components/shared/error-state";
import { SheetPage } from "@/components/shared/form-sheet";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { RecordRows, RowGroup } from "@/components/shared/record-rows";
import { shownTitle } from "@/components/shared/shown-element";
import { StatusBadge } from "@/components/shared/status-badge";
import { useErasedRecord, useRefusal } from "@/components/shared/use-refused-record";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCurrentUser } from "@/lib/session";
import {
  propertyKey,
  useInAgency,
  useProperty,
  usePropertyOverview,
  useCanEditProperty,
  type Property,
  type PropertyOverview,
} from "../../shared/api/use-properties";
import { PriceText } from "../../shared/components/price-text";
import { totalAreaField } from "../../shared/details";
import { hasField } from "../../shared/fields";
import { counted, formatPlace, mainArea } from "../../shared/format";
import { categoryLabels, hasRent, hasSale, purposeLabels, statuses } from "../../shared/options";
import { RepeatedNotice } from "./repeated-notice";
import { propertyAlbum } from "../api/photo-album";
import { useForgetRefused } from "../api/use-forget-refused";
import { usePhotos } from "../api/use-photos";
import type { DealSlots } from "./deal-slots";
import { FeaturesSection } from "./features-section";
import { FollowedDealsSection } from "./followed-deals-section";
import { HistorySection } from "./history-section";
import { ListingSection, type CaptorSlot } from "./listing-section";
import { LocationSection } from "./location-section";
import { MissingSection, type MissingItem } from "./missing-section";
import { OverviewSections } from "./overview-sections";
import { goToAddPhotos, PhotoStrip } from "./photo-strip";
import { PhotosSection } from "./photos-section";
import { PricesSection } from "./prices-section";
import { PurposeSection } from "./purpose-section";
import { RemovalSection } from "./removal-section";
import { SoldNotice } from "./sold-notice";
import { StatusAction } from "./status-action";
import { DescriptionSection, NotesSection } from "./text-sections";
import { useEditors } from "./use-editors";

const sections = {
  listing: { id: "captacao", title: "Captação" },
  missing: { id: "falta-preencher", title: "Falta preencher" },
  photos: { id: "fotos", title: "Fotos" },
  purpose: { id: "finalidade", title: "Finalidade e título" },
  prices: { id: "precos", title: "Preços" },
  features: { id: "caracteristicas", title: "Características" },
  location: { id: "localizacao", title: "Localização" },
  description: { id: "descricao", title: "Descrição" },
  notes: { id: "anotacoes", title: "Anotações internas" },
  history: { id: "historico", title: "Histórico" },
  deals: { id: "negocios", title: "Negócios" },
  followed: { id: "negocios-de-outras-pessoas", title: "Negócios de outras pessoas" },
  removal: { id: "remover", title: "Remover imóvel" },
};
type SectionName = keyof typeof sections;

const groups = { people: "Pessoas e negócios", property: "O imóvel", papers: "Documentos e registro" };
type Group = keyof typeof groups;

// A section of another feature, which the route in app/ gives to this page.
export type ExtraSection = {
  id: string;
  title: string;
  // In the order given: in "people" before what is of the captor's deals, in "papers" before the notes.
  group: Group;
  // Without it the section is not shown.
  permission?: string;
  // Neither shown nor listed in a property only for sale.
  onlyForRent?: boolean;
  // Without the permission it draws nothing, but stays mounted, to say what was lost with it.
  hidesItself?: boolean;
  // It stays when the data of the property was erased.
  staysErased?: boolean;
  // The item of "Falta preencher" for what the section says, with `onMissing`, that it lacks.
  missing?: { label: string; before: MissingField };
  Content: React.ComponentType<{ id: string; title: string; property: Property; onMissing: OnMissing }>;
};

type OnMissing = (id: string, solve: (() => void) | null) => void;
type MissingField = Property["missing"][number];

// The photos are not among what the API says is missing.
const addPhotos: MissingItem = {
  name: "photos",
  label: "Fotos",
  solve: goToAddPhotos,
};
const missingLabels: Record<MissingField, string> = {
  price: "Preço",
  area: "Área",
  bedrooms: "Quartos",
  address: "CEP e número",
  description: "Descrição",
};
const missingOrder: MissingField[] = ["price", "area", "bedrooms", "address", "description"];

// Reads what the notices above the rows say, from when the page opens, and tells when there is nothing more to wait for.
export type TopReadingsSlot = React.ComponentType<{
  id: string;
  property: Property | undefined;
  // Whether this person reads the whole record.
  isAllowed: boolean;
  onRead: () => void;
}>;

// How long the rest of the record waits for those notices, from when the property comes.
const longestWait = 1_000;

// Once shown, the rest of the record never goes back to waiting.
function useWaitForTop(hasArrived: boolean, waits: boolean) {
  const [isOver, setOver] = useState(!waits);
  useEffect(() => {
    if (!hasArrived || isOver) return;
    const timer = setTimeout(() => setOver(true), longestWait);
    return () => clearTimeout(timer);
  }, [hasArrived, isOver]);
  return [!isOver, useCallback(() => setOver(true), [])] as const;
}

export function PropertyPage({
  id,
  extra = [],
  deals,
  Notice,
  Captor,
  Send,
  TopReadings,
}: {
  id: string;
  extra?: ExtraSection[];
  deals?: DealSlots;
  // Of another feature, above every section.
  Notice?: React.ComponentType<{ property: Property }>;
  Captor?: CaptorSlot;
  // Gives an available property to a customer. Only for who sees the whole record.
  Send?: React.ComponentType<{ property: Property }>;
  TopReadings?: TopReadingsSlot;
}) {
  const inAgency = useInAgency();
  const overviewQuery = usePropertyOverview(id, inAgency);
  const { sees_everything: seesAll = !inAgency } = overviewQuery.data?.listing ?? {};
  const recordQuery = useProperty(id, seesAll);
  // In an agency the overview says whether the page exists: a colleague gets a 404 for the whole record.
  const query = inAgency ? overviewQuery : recordQuery;
  const overviewRefusal = useRefusal(id, overviewQuery);
  const recordRefusal = useRefusal(id, recordQuery);
  const refusal = inAgency ? overviewRefusal : recordRefusal;
  const overview = inAgency && !refusal ? overviewQuery.data : undefined;
  const property = refusal || recordRefusal || !seesAll ? undefined : recordQuery.data;
  // Somebody else became the captor, or the person is not one any more: only the overview is left.
  const hasOnlyOverview = Boolean(overview) && (!seesAll || Boolean(recordRefusal));
  const [sawAll, setSawAll] = useState(false);
  if (property && !sawAll) setSawAll(true);
  const { is_captor = false } = overviewQuery.data?.listing ?? {};
  const [wasCaptor, setWasCaptor] = useState(false);
  if (property && wasCaptor !== is_captor) setWasCaptor(is_captor);
  const stoppedBeingCaptor = hasOnlyOverview && wasCaptor && !is_captor;
  // The refusal of the whole record may come before the overview says why: somebody else is the captor, or it was removed.
  const isAskingWhy =
    inAgency &&
    Boolean(recordRefusal) &&
    overviewQuery.fetchStatus !== "paused" &&
    Math.max(overviewQuery.dataUpdatedAt, overviewQuery.errorUpdatedAt) < recordQuery.errorUpdatedAt;
  const editorOf = useEditors(Boolean(property));
  // Before the next one, which empties the record: the notices leave only when there was something read.
  useForgetRefused(propertyKey(id), refusal ?? (hasOnlyOverview ? "gone" : undefined), hasOnlyOverview);
  useErasedRecord(
    propertyKey(id),
    Boolean(property),
    refusal ?? (hasOnlyOverview && sawAll ? "gone" : undefined),
    stoppedBeingCaptor ? "Você não é mais o captador deste imóvel." : undefined,
    isAskingWhy,
  );
  const { refetch: readOverview } = overviewQuery;
  const isBehind = inAgency && Boolean(recordRefusal);
  useEffect(() => {
    if (isBehind) void readOverview();
  }, [isBehind, readOverview]);
  const shown = property ?? overview;
  const [isWaiting, endWait] = useWaitForTop(Boolean(property), Boolean(TopReadings));
  const rest = isWaiting ? undefined : property;
  const canEdit = useCanEditProperty(property ?? {}) && Boolean(property);
  // The same for every reason and at any time: it tells nobody which one it was.
  const whereItWent = inAgency
    ? "Ele pode ter sido removido, ter saído da imobiliária com o corretor que captou ou não estar mais disponível para você."
    : "Ele pode ter sido removido.";
  const refused = refusal && {
    title: refusal === "gone" ? "Não encontramos este imóvel" : pageForbidden.title,
    description: refusal === "gone" ? whereItWent : "Você não tem permissão para ver este imóvel.",
  };

  function retry() {
    shownTitle()?.focus();
    void query.refetch();
    if (inAgency && seesAll) void recordQuery.refetch();
  }

  return (
    <SheetPage value={id}>
      {TopReadings && (
        <TopReadings id={id} property={property} isAllowed={seesAll && !refusal && !recordRefusal} onRead={endWait} />
      )}
      {/* The gap is of what arrives. With space-y, it is of the header, which may be drawn without it after the rows come. */}
      <div className="[&>*+*]:mt-6">
        <PageHeader
          title={refused ? refused.title : (shown?.title ?? "Imóvel")}
          description={refused?.description}
          before={<BackLink href="/imoveis">Imóveis</BackLink>}
          details={
            shown && (
              <PropertyDetails property={shown}>
                {property && !property.anonymized_at ? (
                  <>
                    {Send && property.status === "available" && <Send property={property} />}
                    {deals && <deals.Create property={property} />}
                    {canEdit && <StatusAction property={property} editor={editorOf("situacao")} Deals={deals?.Counts} />}
                  </>
                ) : (
                  overview && hasOnlyOverview && deals && hasSale(overview.purpose) && <deals.CreateOfTeam property={overview} />
                )}
              </PropertyDetails>
            )
          }
        />
        {refused && (
          <Button asChild className="h-11 md:h-9">
            <Link href="/imoveis">Ver imóveis</Link>
          </Button>
        )}
        {!shown && !refused && query.isError && (
          <ErrorState
            description="Não foi possível carregar este imóvel."
            retrying={query.isFetching}
            onRetry={retry}
          />
        )}
        {shown && (query.isRefetchError || (property && recordQuery.isRefetchError)) && (
          <LoadFailure retrying={query.isFetching || recordQuery.isFetching} onRetry={retry}>
            Não foi possível atualizar.
          </LoadFailure>
        )}
        {((!shown && !refused && query.isPending) ||
          (overview && !property && !hasOnlyOverview && !recordQuery.isError) ||
          (property && isWaiting)) && <LoadingRows rows={8} />}
        {overview && !property && !hasOnlyOverview && recordQuery.isError && (
          <LoadFailure retrying={recordQuery.isFetching} onRetry={retry}>
            Não foi possível carregar o resto da ficha.
          </LoadFailure>
        )}
        {overview && !property && (hasOnlyOverview || recordQuery.isError) && <Overview overview={overview} Deals={deals?.OfTeam} />}
        {rest?.anonymized_at && (
          <Alert role="note">
            <Info aria-hidden />
            <AlertDescription className="text-foreground">
              Os dados deste imóvel foram apagados a pedido do proprietário. Ele não pode mais ser editado.
            </AlertDescription>
          </Alert>
        )}
        {rest?.may_be_repeated_of && rest.may_be_repeated_of.length > 0 && (
          <RepeatedNotice others={rest.may_be_repeated_of} />
        )}
        {rest && !rest.anonymized_at && Notice && <Notice property={rest} />}
        {rest && canEdit && deals && <SoldNotice property={rest} Deals={deals.Counts} />}
        {rest && !rest.anonymized_at && (
          <div className="max-w-3xl">
            <PhotoStrip propertyId={id} canEdit={canEdit} />
          </div>
        )}
        {rest && <Sections property={rest} extra={extra} Deals={deals?.Counts} editorOf={editorOf} Captor={Captor} />}
      </div>
    </SheetPage>
  );
}

function PropertyDetails({ property, children }: { property: Property | PropertyOverview; children: React.ReactNode }) {
  const { category, code, purpose, status } = property;
  return (
    <div className="space-y-2">
      <p className="text-sm text-muted-foreground wrap-anywhere">
        {purposeLabels[purpose]} · {categoryLabels[category]} · {formatPlace(property)}
      </p>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
        <StatusBadge status={statuses[status]} />
        <span className="tabular-nums">{code}</span>
        <CopyButton text={code}>{`Copiar código ${code}`}</CopyButton>
      </div>
      <div className="text-xl">
        <PriceText property={property} charges={property} />
      </div>
      <Facts property={property} />
      <div className="flex flex-wrap items-start gap-2 pt-1 empty:hidden">{children}</div>
    </div>
  );
}

// Only what is filled.
function Facts({ property }: { property: Property | PropertyOverview }) {
  const { bathrooms, bedrooms, parking_spaces, suites } = property;
  const area = mainArea(property);
  const all: [LucideIcon, string | number | false | null | undefined][] = [
    [BedDouble, bedrooms && `${counted(bedrooms, "quarto", "quartos")}${suites ? `, ${counted(suites, "suíte", "suítes")}` : ""}`],
    [Bath, bathrooms && counted(bathrooms, "banheiro", "banheiros")],
    [Car, parking_spaces && counted(parking_spaces, "vaga", "vagas")],
    [Ruler, area],
  ];
  const facts = all.filter(([, text]) => text);
  if (facts.length === 0) return null;
  return (
    <ul className="flex flex-wrap gap-x-4 gap-y-1 text-sm">
      {facts.map(([Icon, text]) => (
        <li key={String(text)} className="flex items-center gap-1.5">
          <Icon className="size-4 shrink-0 text-muted-foreground" aria-hidden />
          {text}
        </li>
      ))}
    </ul>
  );
}

const column = "max-w-3xl space-y-6";

function Overview({ overview, Deals }: { overview: PropertyOverview; Deals: DealSlots["OfTeam"] | undefined }) {
  const seesDeals = useCurrentUser().data?.workspace?.permissions.includes("customer:read") && Deals;
  return (
    <div className={column}>
      <RecordRows>
        <RowGroup title={groups.people}>
          <ListingSection {...sections.listing} listing={overview.listing} />
          {seesDeals && Deals && <Deals {...sections.deals} property={overview} />}
        </RowGroup>
        <RowGroup title={groups.property}>
          <OverviewSections overview={overview} headings={sections} />
        </RowGroup>
      </RecordRows>
    </div>
  );
}

function placeOf(field: MissingField, { category, purpose, sale_price_cents, zip_code }: Property) {
  const places: Record<MissingField, { section: SectionName; field: string }> = {
    price: {
      section: "prices",
      field: hasSale(purpose) && typeof sale_price_cents !== "number" ? "sale_price" : "rent",
    },
    area: {
      section: "features",
      field: hasField(category, "private_area") ? "private_area" : totalAreaField(category),
    },
    bedrooms: { section: "features", field: "bedrooms" },
    address: { section: "location", field: zip_code ? "number" : "zip_code" },
    description: { section: "description", field: "text" },
  };
  return places[field];
}

function Sections({
  property,
  extra,
  Deals,
  editorOf,
  Captor,
}: {
  property: Property;
  extra: ExtraSection[];
  Deals: DealSlots["Counts"] | undefined;
  editorOf: ReturnType<typeof useEditors>;
  Captor: CaptorSlot | undefined;
}) {
  const canEdit = useCanEditProperty(property);
  const permissions = useCurrentUser().data?.workspace?.permissions ?? [];
  const { anonymized_at, can_manage, id, listing } = property;
  // No id: the captor already sees every deal of the account.
  const followsDeals = Boolean(listing?.is_captor && listing.following_captor_id);
  const [solutions, setSolutions] = useState<Record<string, (() => void) | null>>({});
  const onMissing = useCallback<OnMissing>((section, solve) => {
    setSolutions((before) => ({ ...before, [section]: solve }));
  }, []);

  const isAllowed = ({ permission }: ExtraSection) => !permission || permissions.includes(permission);
  const kept = extra.filter(
    ({ onlyForRent, staysErased }) => (!anonymized_at || staysErased) && (!onlyForRent || hasRent(property.purpose)),
  );
  const allowed = kept.filter(isAllowed);
  function fill(missingField: MissingField, opener: HTMLElement) {
    const { section, field } = placeOf(missingField, property);
    editorOf(sections[section].id).show(opener, field);
  }
  const editable = (name: SectionName) => ({ ...sections[name], property, editor: editorOf(sections[name].id) });
  const photos = usePhotos(propertyAlbum(id)).data;
  // The ones that come from an agency arrive by themselves.
  const hasNoPhoto = photos?.data.length === 0 && !photos.meta.photos_waiting;
  const ofFields = missingOrder.flatMap((name): MissingItem[] => [
    ...allowed.flatMap(({ id, missing }) => {
      const solve = solutions[id];
      return missing?.before === name && solve ? [{ name: id, label: missing.label, solve }] : [];
    }),
    ...(property.missing.includes(name)
      ? [{ name, label: missingLabels[name], solve: (opener: HTMLElement) => fill(name, opener) }]
      : []),
  ]);
  const missing = hasNoPhoto ? [addPhotos, ...ofFields] : ofFields;
  const hasMissing = canEdit && missing.length > 0;
  const extrasOf = (wanted: Group) =>
    kept
      .filter((section) => section.group === wanted && (section.hidesItself || isAllowed(section)))
      .map(({ Content, id, title }) => <Content key={id} id={id} title={title} property={property} onMissing={onMissing} />);
  const hasPeople = Boolean(listing) || followsDeals || allowed.some(({ group }) => group === "people");

  return (
    <div className={column}>
      {hasMissing && <MissingSection {...sections.missing} missing={missing} />}
      <RecordRows>
        {hasPeople && (
          <RowGroup title={groups.people}>
            {listing && (
              <ListingSection
                {...sections.listing}
                listing={listing}
                property={property}
                Captor={anonymized_at ? undefined : Captor}
              />
            )}
            {extrasOf("people")}
            {followsDeals && <FollowedDealsSection {...sections.followed} propertyId={id} />}
          </RowGroup>
        )}
        <RowGroup title={groups.property}>
          {!anonymized_at && <PhotosSection {...sections.photos} property={property} />}
          <PricesSection {...editable("prices")} Deals={Deals} />
          {!anonymized_at && (
            <>
              <FeaturesSection {...editable("features")} />
              <LocationSection {...editable("location")} />
              <DescriptionSection {...editable("description")} />
              <PurposeSection {...editable("purpose")} />
            </>
          )}
          {extrasOf("property")}
        </RowGroup>
        <RowGroup title={groups.papers}>
          {extrasOf("papers")}
          {!anonymized_at && (canEdit || listing?.sees_everything) && <NotesSection {...editable("notes")} />}
          <HistorySection {...sections.history} propertyId={id} />
        </RowGroup>
      </RecordRows>
      {can_manage && canEdit && <RemovalSection {...sections.removal} property={property} Deals={Deals} />}
    </div>
  );
}
