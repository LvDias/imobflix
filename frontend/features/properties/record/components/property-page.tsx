"use client";

import { cn } from "cn";
import { Info } from "lucide-react";
import Link from "next/link";
import { useCallback, useState } from "react";
import { BackLink } from "@/components/shared/back-link";
import { CopyButton } from "@/components/shared/copy-button";
import { ErrorState } from "@/components/shared/error-state";
import { SheetPage } from "@/components/shared/form-sheet";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { SectionJump } from "@/components/shared/record-section";
import { shownTitle } from "@/components/shared/shown-element";
import { StatusBadge } from "@/components/shared/status-badge";
import { useErasedRecord, useRefusal } from "@/components/shared/use-refused-record";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCurrentUser } from "@/lib/session";
import { propertyKey, useProperty, usePropertyPermissions, type Property } from "../../shared/api/use-properties";
import { PriceText } from "../../shared/components/price-text";
import { totalAreaField } from "../../shared/details";
import { hasField } from "../../shared/fields";
import { formatPlace } from "../../shared/format";
import { categoryLabels, hasRent, hasSale, purposeLabels, statuses } from "../../shared/options";
import { useForgetRefused } from "../api/use-forget-refused";
import type { DealSlots } from "./deal-slots";
import { FeaturesSection } from "./features-section";
import { HistorySection } from "./history-section";
import { LocationSection } from "./location-section";
import { MissingSection, type MissingItem } from "./missing-section";
import { PhotosSection } from "./photos-section";
import { PricesSection } from "./prices-section";
import { PurposeSection } from "./purpose-section";
import { RemovalSection } from "./removal-section";
import { SoldNotice } from "./sold-notice";
import { StatusAction } from "./status-action";
import { DescriptionSection, NotesSection } from "./text-sections";
import { useEditors } from "./use-editors";

const sections = {
  missing: { id: "falta-preencher", title: "Falta preencher" },
  photos: { id: "fotos", title: "Fotos" },
  purpose: { id: "finalidade", title: "Finalidade e título" },
  prices: { id: "precos", title: "Preços" },
  features: { id: "caracteristicas", title: "Características" },
  location: { id: "localizacao", title: "Localização" },
  description: { id: "descricao", title: "Descrição" },
  notes: { id: "anotacoes", title: "Anotações internas" },
  history: { id: "historico", title: "Histórico" },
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
}: {
  id: string;
  extra?: ExtraSection[];
  deals?: DealSlots;
  // Of another feature, above every section.
  Notice?: React.ComponentType<{ property: Property }>;
}) {
  const query = useProperty(id);
  const { canWrite } = usePropertyPermissions();
  const refusal = useRefusal(id, query);
  const property = refusal ? undefined : query.data;
  const editorOf = useEditors(Boolean(property));
  useErasedRecord(propertyKey(id), Boolean(property), refusal);
  useForgetRefused(propertyKey(id), refusal);
  const refused = refusal && {
    title: refusal === "gone" ? "Não encontramos este imóvel" : pageForbidden.title,
    description: refusal === "gone" ? "Ele pode ter sido removido." : "Você não tem permissão para ver este imóvel.",
  };

  function retry() {
    shownTitle()?.focus();
    void query.refetch();
  }

  return (
    <SheetPage value={id}>
      <div className="space-y-6">
        <PageHeader
          title={refused ? refused.title : (property?.title ?? "Imóvel")}
          description={refused?.description}
          before={<BackLink href="/imoveis">Imóveis</BackLink>}
          details={property && <PropertyDetails property={property} />}
          actions={
            property &&
            !property.anonymized_at && (
              <>
                {deals && <deals.Create property={property} />}
                {canWrite && <StatusAction property={property} editor={editorOf("situacao")} Deals={deals?.Counts} />}
              </>
            )
          }
        />
        {refused && (
          <Button asChild className="h-11 md:h-9">
            <Link href="/imoveis">Ver imóveis</Link>
          </Button>
        )}
        {!property && !refused && query.isError && (
          <ErrorState
            description="Não foi possível carregar este imóvel."
            retrying={query.isFetching}
            onRetry={retry}
          />
        )}
        {property && query.isRefetchError && (
          <LoadFailure retrying={query.isFetching} onRetry={retry}>
            Não foi possível atualizar.
          </LoadFailure>
        )}
        {!property && !refused && query.isPending && <LoadingRows rows={8} />}
        {property?.anonymized_at && (
          <Alert role="note">
            <Info aria-hidden />
            <AlertDescription className="text-foreground">
              Os dados deste imóvel foram apagados a pedido do proprietário. Ele não pode mais ser editado.
            </AlertDescription>
          </Alert>
        )}
        {property && !property.anonymized_at && Notice && <Notice property={property} />}
        {property && canWrite && deals && <SoldNotice property={property} Deals={deals.Counts} />}
        {property && <Sections property={property} extra={extra} Deals={deals?.Counts} editorOf={editorOf} />}
      </div>
    </SheetPage>
  );
}

function PropertyDetails({ property }: { property: Property }) {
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
}: {
  property: Property;
  extra: ExtraSection[];
  Deals: DealSlots["Counts"] | undefined;
  editorOf: ReturnType<typeof useEditors>;
}) {
  const { canWrite } = usePropertyPermissions();
  const permissions = useCurrentUser().data?.workspace?.permissions ?? [];
  const { anonymized_at, can_manage, id } = property;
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
    ["notes", canWrite && <NotesSection key="notes" {...editable("notes")} />],
    ["history", <HistorySection key="history" {...sections.history} propertyId={id} />],
    ["removal", can_manage && <RemovalSection key="removal" {...sections.removal} property={property} Deals={Deals} />],
  ];
  const rows = main
    .filter(([name, content]) => content && (!anonymized_at || staysErased.includes(name)))
    .map(([name, content]) => ({
      name,
      content,
      following: kept.filter((section) => section.hidesItself || isAllowed(section)).filter(({ place }) => place !== "side" && place.after === name),
    }));
  const missing = missingOrder.flatMap((name): MissingItem[] => [
    ...allowed.flatMap(({ id, missing }) => {
      const solve = solutions[id];
      return missing?.before === name && solve ? [{ name: id, label: missing.label, solve }] : [];
    }),
    ...(property.missing.includes(name)
      ? [{ name, label: missingLabels[name], solve: (opener: HTMLElement) => fill(name, opener) }]
      : []),
  ]);
  const hasMissing = canWrite && missing.length > 0;
  const jumps = [
    ...(hasMissing ? [sections.missing] : []),
    ...side,
    ...rows.flatMap(({ name, following }) => [sections[name], ...following.filter(isAllowed)]),
  ];
  const draw = ({ Content, id, title }: ExtraSection) => (
    <Content key={id} id={id} title={title} property={property} onMissing={onMissing} />
  );

  return (
    <>
      <SectionJump sections={jumps} />
      <div
        className={cn(
          "grid gap-6",
          side.length > 0 && "lg:grid-cols-[minmax(0,1fr)_320px] lg:grid-rows-[auto_1fr] lg:items-start",
        )}
      >
        {hasMissing && (
          <div className="min-w-0 lg:col-start-1 lg:row-start-1">
            <MissingSection {...sections.missing} missing={missing} />
          </div>
        )}
        {side.length > 0 && (
          <div className="min-w-0 space-y-6 lg:col-start-2 lg:row-span-2 lg:row-start-1">{side.map(draw)}</div>
        )}
        <div className="min-w-0 space-y-6 lg:col-start-1">
          {rows.flatMap(({ content, following }) => [content, ...following.map(draw)])}
        </div>
      </div>
    </>
  );
}
