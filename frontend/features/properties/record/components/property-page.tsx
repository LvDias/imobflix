"use client";

import { cn } from "cn";
import { Info } from "lucide-react";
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
import { SectionJump } from "@/components/shared/record-section";
import { shownElement, shownTitle } from "@/components/shared/shown-element";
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
import { formatPlace } from "../../shared/format";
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

// What an anonymized owner leaves in the property.
const staysErased: SectionName[] = ["prices", "history", "removal"];

// A section of another feature, which the route in app/ gives to this page.
export type ExtraSection = {
  id: string;
  title: string;
  // Beside the others in a wide window and before them in a narrow one, or right after one of them.
  place: "side" | { after: SectionName };
  // Without it the section is neither shown nor listed in "Ir para".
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
  solve: () => shownElement("[data-add-photos]")?.focus(),
};
const missingLabels: Record<MissingField, string> = {
  price: "Preço",
  area: "Área",
  bedrooms: "Quartos",
  address: "CEP e número",
  description: "Descrição",
};
const missingOrder: MissingField[] = ["price", "area", "bedrooms", "address", "description"];

export function PropertyPage({
  id,
  extra = [],
  deals,
  Notice,
  Captor,
  Send,
}: {
  id: string;
  extra?: ExtraSection[];
  deals?: DealSlots;
  // Of another feature, above every section.
  Notice?: React.ComponentType<{ property: Property }>;
  Captor?: CaptorSlot;
  // Gives an available property to a customer. Only for who sees the whole record.
  Send?: React.ComponentType<{ property: Property }>;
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
  useErasedRecord(
    propertyKey(id),
    Boolean(property),
    refusal ?? (hasOnlyOverview && sawAll ? "gone" : undefined),
    stoppedBeingCaptor ? "Você não é mais o captador deste imóvel." : undefined,
    isAskingWhy,
  );
  useForgetRefused(propertyKey(id), refusal ?? (hasOnlyOverview ? "gone" : undefined), hasOnlyOverview);
  const { refetch: readOverview } = overviewQuery;
  const isBehind = inAgency && Boolean(recordRefusal);
  useEffect(() => {
    if (isBehind) void readOverview();
  }, [isBehind, readOverview]);
  const shown = property ?? overview;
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
      <div className="space-y-6">
        <PageHeader
          title={refused ? refused.title : (shown?.title ?? "Imóvel")}
          description={refused?.description}
          before={<BackLink href="/imoveis">Imóveis</BackLink>}
          details={
            shown && (
              <PropertyDetails property={shown}>
                {Send && property?.status === "available" && !property.anonymized_at && <Send property={property} />}
              </PropertyDetails>
            )
          }
          actions={
            property && !property.anonymized_at ? (
              <>
                {deals && <deals.Create property={property} />}
                {canEdit && <StatusAction property={property} editor={editorOf("situacao")} Deals={deals?.Counts} />}
              </>
            ) : (
              overview && hasOnlyOverview && deals && hasSale(overview.purpose) && <deals.CreateOfTeam property={overview} />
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
        {!shown && !refused && query.isPending && <LoadingRows rows={8} />}
        {overview && !property && !hasOnlyOverview && !recordQuery.isError && <LoadingRows rows={8} />}
        {overview && !property && !hasOnlyOverview && recordQuery.isError && (
          <LoadFailure retrying={recordQuery.isFetching} onRetry={retry}>
            Não foi possível carregar o resto da ficha.
          </LoadFailure>
        )}
        {overview && !property && (hasOnlyOverview || recordQuery.isError) && <Overview overview={overview} Deals={deals?.OfTeam} />}
        {property?.anonymized_at && (
          <Alert role="note">
            <Info aria-hidden />
            <AlertDescription className="text-foreground">
              Os dados deste imóvel foram apagados a pedido do proprietário. Ele não pode mais ser editado.
            </AlertDescription>
          </Alert>
        )}
        {property?.may_be_repeated_of && property.may_be_repeated_of.length > 0 && (
          <RepeatedNotice others={property.may_be_repeated_of} />
        )}
        {property && !property.anonymized_at && Notice && <Notice property={property} />}
        {property && canEdit && deals && <SoldNotice property={property} Deals={deals.Counts} />}
        {property && <Sections property={property} extra={extra} Deals={deals?.Counts} editorOf={editorOf} Captor={Captor} />}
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
      {children}
    </div>
  );
}

const grid = "grid gap-6";
const withSide = "lg:grid-cols-[minmax(0,1fr)_320px] xl:grid-cols-[minmax(0,1fr)_400px] lg:grid-rows-[auto_1fr] lg:items-start";
const sideClass = "min-w-0 space-y-6 lg:col-start-2 lg:row-span-2 lg:row-start-1";
const mainClass = "min-w-0 space-y-6 lg:col-start-1";

function Overview({ overview, Deals }: { overview: PropertyOverview; Deals: DealSlots["OfTeam"] | undefined }) {
  const seesDeals = useCurrentUser().data?.workspace?.permissions.includes("customer:read") && Deals;
  const { listing, prices, features, location, description } = sections;
  return (
    <>
      <SectionJump sections={[listing, ...(seesDeals ? [sections.deals] : []), prices, features, location, description]} />
      <div className={cn(grid, withSide)}>
        <div className={sideClass}>
          <ListingSection {...listing} listing={overview.listing} />
          {seesDeals && Deals && <Deals {...sections.deals} property={overview} />}
        </div>
        <div className={mainClass}>
          <OverviewSections overview={overview} headings={sections} />
        </div>
      </div>
    </>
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
  const side = allowed.filter(({ place }) => place === "side");
  function fill(missingField: MissingField, opener: HTMLElement) {
    const { section, field } = placeOf(missingField, property);
    editorOf(sections[section].id).show(opener, field);
  }
  const editable = (name: SectionName) => ({ ...sections[name], property, editor: editorOf(sections[name].id) });
  const main: [SectionName, React.ReactNode][] = [
    ["photos", <PhotosSection key="photos" {...sections.photos} property={property} />],
    ["purpose", <PurposeSection key="purpose" {...editable("purpose")} />],
    ["prices", <PricesSection key="prices" {...editable("prices")} />],
    ["features", <FeaturesSection key="features" {...editable("features")} />],
    ["location", <LocationSection key="location" {...editable("location")} />],
    ["description", <DescriptionSection key="description" {...editable("description")} />],
    ["notes", (canEdit || listing?.sees_everything) && <NotesSection key="notes" {...editable("notes")} />],
    ["history", <HistorySection key="history" {...sections.history} propertyId={id} />],
    ["removal", can_manage && canEdit && <RemovalSection key="removal" {...sections.removal} property={property} Deals={Deals} />],
  ];
  const rows = main
    .filter(([name, content]) => content && (!anonymized_at || staysErased.includes(name)))
    .map(([name, content]) => ({
      name,
      content,
      following: kept.filter((section) => section.hidesItself || isAllowed(section)).filter(({ place }) => place !== "side" && place.after === name),
    }));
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
  const jumps = [
    ...(hasMissing ? [sections.missing] : []),
    ...(listing ? [sections.listing] : []),
    ...side,
    ...(followsDeals ? [sections.followed] : []),
    ...rows.flatMap(({ name, following }) => [sections[name], ...following.filter(isAllowed)]),
  ];
  const draw = ({ Content, id, title }: ExtraSection) => (
    <Content key={id} id={id} title={title} property={property} onMissing={onMissing} />
  );

  const hasSide = side.length > 0 || Boolean(listing);

  return (
    <>
      <SectionJump sections={jumps} />
      <div className={cn(grid, hasSide && withSide)}>
        {hasMissing && (
          <div className="min-w-0 lg:col-start-1 lg:row-start-1">
            <MissingSection {...sections.missing} missing={missing} />
          </div>
        )}
        {hasSide && (
          <div className={sideClass}>
            {listing && (
              <ListingSection
                {...sections.listing}
                listing={listing}
                property={property}
                Captor={anonymized_at ? undefined : Captor}
              />
            )}
            {side.map(draw)}
            {followsDeals && <FollowedDealsSection {...sections.followed} propertyId={id} />}
          </div>
        )}
        <div className={mainClass}>
          {rows.flatMap(({ content, following }) => [content, ...following.map(draw)])}
        </div>
      </div>
    </>
  );
}
