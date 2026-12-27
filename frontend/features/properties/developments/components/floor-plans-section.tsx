"use client";

import { CircleCheck, CircleOff, Clock, Plus } from "lucide-react";
import { useId, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatDay } from "@/components/shared/dates";
import { failureText } from "@/components/shared/failure-text";
import { useLandingAfterRow } from "@/components/shared/focus-next";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { changeNotSaved } from "@/components/shared/messages";
import { formatMoney } from "@/components/shared/money";
import { RecordSection } from "@/components/shared/record-section";
import { shownElement } from "@/components/shared/shown-element";
import { StatusBadge, type Status } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { RecordSheet } from "../../record/components/record-form";
import type { Editor } from "../../record/components/use-editors";
import { usePropertyPermissions } from "../../shared/api/use-properties";
import { mainFeatures } from "../../shared/format";
import { useDevelopmentWrites, useFloorPlanWrites, type Development, type FloorPlan } from "../api/use-developments";
import { termsText } from "../format";
import type { Availability } from "../schemas/floor-plan";
import type { DevelopmentDealSlots } from "./deal-slots";
import { availabilityLabels, FloorPlanForm, type PlanRecord } from "./floor-plan-form";
import { FloorPlanImages } from "./floor-plan-images";
import { InstallmentSimulation, type PricedPlan } from "./installment-simulation";
import type { PriceListEditor } from "./price-list-form";
import { PriceListSummary } from "./price-list-summary";

const availabilityStatus: Record<Availability, Status> = {
  available: { label: availabilityLabels.available, icon: CircleCheck, tone: "success" },
  few_units: { label: availabilityLabels.few_units, icon: Clock, tone: "warning" },
  unavailable: { label: availabilityLabels.unavailable, icon: CircleOff, tone: "muted" },
};

const isStale = (error: unknown) => error instanceof ApiError && error.detail?.code === "conflict";
const headingId = (planId: string) => `planta-${planId}`;

// Who sends it is in the profile, another feature: the route in app/ gives these pieces.
export type SendSlots = {
  Plan: React.ComponentType<{ development: Development; plan: FloorPlan }>;
  Notices: React.ComponentType<{ development: Development }>;
};

const hasPrice = (plan: FloorPlan): plan is FloorPlan & PricedPlan => Boolean(plan.price);
const canSend = ({ availability }: FloorPlan) => availability !== "unavailable";

type PlanEditor = {
  plan: FloorPlan | undefined;
  show: (opener: HTMLElement, plan?: FloorPlan) => void;
  onPlanSaved: (planId: string) => void;
  editor: Editor;
};

// "Falta preencher" opens it too. After a plan is saved the focus goes to its heading; without saving, back to the button.
export function usePlanEditor(sectionId: string): PlanEditor {
  const [{ open, plan }, setEditing] = useState<{ open: boolean; plan?: FloorPlan }>({ open: false });
  const opener = useRef<HTMLElement>(null);
  const savedId = useRef<string>(undefined);
  function show(button: HTMLElement, chosen?: FloorPlan) {
    opener.current = button;
    savedId.current = undefined;
    setEditing({ open: true, plan: chosen });
  }
  return {
    plan,
    show,
    onPlanSaved(planId) {
      savedId.current = planId;
    },
    editor: {
      field: undefined,
      show: (button) => show(button),
      sheet: {
        open,
        // The plan stays while the sheet closes, or its title would change on the way out.
        onOpenChange: (next) => setEditing({ open: next, plan }),
        onCloseAutoFocus(event) {
          event.preventDefault();
          const saved = savedId.current && shownElement(`#${headingId(savedId.current)}`);
          const button = opener.current?.isConnected ? opener.current : null;
          (saved || button || shownElement(`#${sectionId}`))?.focus();
        },
      },
    },
  };
}

export function FloorPlansSection({
  development,
  editor: { editor, onPlanSaved, plan: editing, show },
  listEditor,
  CreateDeal,
  send,
  ...section
}: {
  id: string;
  title: string;
  development: Development;
  editor: PlanEditor;
  listEditor: PriceListEditor;
  CreateDeal: DevelopmentDealSlots["Create"] | undefined;
  send: SendSlots | undefined;
}) {
  const { canWrite } = usePropertyPermissions();
  const { reload } = useDevelopmentWrites();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { can_manage, category, floor_plans: plans, id, price_list: list } = development;
  const record: PlanRecord = { id, plan: editing, category };
  const [images, setImages] = useState<{ open: boolean; plan: FloorPlan }>();
  const imagesOpener = useRef<HTMLElement>(null);
  const planOfImages = plans.find((plan) => plan.id === images?.plan.id) ?? images?.plan;
  const [simulation, setSimulation] = useState<{ open: boolean; plan: PricedPlan }>();
  const simulationOpener = useRef<HTMLElement>(null);
  // A plan that left, or lost its price, must not take the open sheet away.
  const simulated = plans.filter(hasPrice).find((plan) => plan.id === simulation?.plan.id) ?? simulation?.plan;

  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      action={
        canWrite && (
          <Button variant="outline" className="h-11 md:h-9" onClick={(event) => show(event.currentTarget)}>
            <Plus aria-hidden />
            Adicionar planta
          </Button>
        )
      }
    >
      <PriceListSummary development={development} editor={listEditor} sectionRef={headingRef} />
      {send && plans.some(canSend) && <send.Notices development={development} />}
      {plans.length === 0 && <p className="text-sm text-muted-foreground">Nenhuma planta ainda.</p>}
      {plans.length > 0 && (
        <ul className="divide-y">
          {plans.map((plan) => (
            <PlanRow
              key={plan.id}
              developmentId={id}
              plan={plan}
              canRemove={canWrite && can_manage}
              onEdit={canWrite ? (opener) => show(opener, plan) : undefined}
              onPrice={
                canWrite && list ? (opener) => listEditor.show(opener, list.id, `prices.${plan.id}.price`) : undefined
              }
              onImages={(opener) => {
                imagesOpener.current = opener;
                setImages({ open: true, plan });
              }}
              onSimulate={
                hasPrice(plan)
                  ? (opener) => {
                      simulationOpener.current = opener;
                      setSimulation({ open: true, plan });
                    }
                  : undefined
              }
              createDeal={CreateDeal && <CreateDeal development={development} plan={plan} />}
              sendPlan={send && canSend(plan) && <send.Plan development={development} plan={plan} />}
              sectionRef={headingRef}
            />
          ))}
        </ul>
      )}
      {/* Outside of the rows: a floor plan that somebody else removed must not take the open sheet away while it sends. */}
      {images && planOfImages && (
        <FloorPlanImages
          developmentId={id}
          plan={planOfImages}
          open={images.open}
          onOpenChange={(open) => setImages({ open, plan: planOfImages })}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            (imagesOpener.current?.isConnected ? imagesOpener.current : headingRef.current)?.focus();
          }}
        />
      )}
      {simulation && simulated && (
        <InstallmentSimulation
          development={development}
          plan={simulated}
          open={simulation.open}
          onOpenChange={(open) => setSimulation({ open, plan: simulated })}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            (simulationOpener.current?.isConnected ? simulationOpener.current : headingRef.current)?.focus();
          }}
        />
      )}
      {canWrite && (
        <RecordSheet
          title={editing ? "Editar planta" : "Adicionar planta"}
          record={record}
          reload={async () => {
            const current = await reload(id);
            const plan = current?.floor_plans.find((other) => other.id === editing?.id);
            return plan && { ...record, plan };
          }}
          editor={editor}
        >
          {(props) => <FloorPlanForm {...props} onPlanSaved={onPlanSaved} />}
        </RecordSheet>
      )}
    </RecordSection>
  );
}

function PlanRow({
  developmentId,
  plan,
  canRemove,
  onEdit,
  onPrice,
  onImages,
  onSimulate,
  createDeal,
  sendPlan,
  sectionRef,
}: {
  developmentId: string;
  plan: FloorPlan;
  canRemove: boolean;
  onEdit: ((opener: HTMLElement) => void) | undefined;
  onPrice: ((opener: HTMLElement) => void) | undefined;
  onImages: (opener: HTMLElement) => void;
  onSimulate: ((opener: HTMLElement) => void) | undefined;
  createDeal: React.ReactNode;
  sendPlan: React.ReactNode;
  sectionRef: React.RefObject<HTMLElement | null>;
}) {
  const { refresh } = useDevelopmentWrites();
  const { check, remove } = useFloorPlanWrites(developmentId);
  const [pending, setPending] = useState<"checking" | "removing">();
  const [showsMore, setShowsMore] = useState(false);
  const moreId = useId();
  const rowRef = useRef<HTMLLIElement>(null);
  // Removed here, or found to be removed by somebody else.
  useLandingAfterRow(rowRef, sectionRef);
  const { availability, checked_on, name } = plan;
  const features = mainFeatures(plan);
  const ofPlan = (
    <>
      {" "}
      <span className="sr-only">{name}</span>
    </>
  );
  const imagesButton = (
    <Button type="button" variant="outline" className="h-11 md:h-9" onClick={(event) => onImages(event.currentTarget)}>
      Imagens ({plan.photos_count}){ofPlan}
    </Button>
  );
  const simulateButton = onSimulate && (
    <Button type="button" variant="outline" className="h-11 md:h-9" onClick={(event) => onSimulate(event.currentTarget)}>
      Simular parcelas{ofPlan}
    </Button>
  );

  async function run(kind: "checking" | "removing", call: () => Promise<unknown>, done: string, what: string) {
    setPending(kind);
    const key = `${kind}-${plan.id}`;
    try {
      await answered(key, call());
      toast.success(done);
    } catch (error) {
      if (saidDoubt(error, key, what, "confira as plantas antes de repetir", { hasName: true })) return await refresh(developmentId);
      const status = error instanceof ApiError ? error.status : undefined;
      if (status === 404 || status === 409) await refresh(developmentId);
      if (error instanceof Error) toast.error(isStale(error) ? changeNotSaved : failureText(error));
    } finally {
      setPending(undefined);
    }
  }

  const buttonProps = {
    type: "button",
    variant: "outline",
    className: "h-11 aria-disabled:opacity-50 md:h-9",
    "aria-disabled": pending !== undefined,
  } as const;

  return (
    <li ref={rowRef} tabIndex={-1} className="flex flex-col gap-3 py-4 first:pt-0 last:pb-0 sm:flex-row">
      <Cover plan={plan} />
      <div className="min-w-0 flex-1 space-y-2 text-sm">
        <h3
          id={headingId(plan.id)}
          tabIndex={-1}
          className="scroll-mt-20 text-base font-semibold wrap-anywhere"
        >
          {name}
        </h3>
        {features && <p className="tabular-nums">{features}</p>}
        <Price plan={plan} />
        {!plan.price && onPrice && (
          <Button {...buttonProps} onClick={(event) => onPrice(event.currentTarget)}>
            Informar preço{ofPlan}
          </Button>
        )}
        <p className="flex flex-wrap items-center gap-2">
          <StatusBadge status={availabilityStatus[availability]} />
          <span className="text-muted-foreground tabular-nums">Conferido em {formatDay(checked_on)}</span>
        </p>
        <div className="flex flex-wrap gap-2 empty:hidden">
          {createDeal}
          {sendPlan}
          {!onEdit && simulateButton}
          {!onEdit && plan.photos_count > 0 && imagesButton}
          {onEdit && (
            <Button
              variant="outline"
              className="h-11 md:h-9"
              aria-expanded={showsMore}
              aria-controls={moreId}
              onClick={() => setShowsMore(!showsMore)}
            >
              Mais ações{ofPlan}
            </Button>
          )}
        </div>
        {/* Only hidden: the focus comes back to the button that opened a sheet or a question. */}
        {onEdit && (
          <div id={moreId} hidden={!showsMore} className="flex flex-wrap gap-2">
            {simulateButton}
            <Button
              {...buttonProps}
              onClick={() => {
                if (!pending) void run("checking", () => check(plan), "Conferência de hoje anotada.", `a conferência da planta “${name}” foi anotada`);
              }}
            >
              {pending === "checking" ? "Salvando…" : "Conferi agora"}
              {ofPlan}
            </Button>
            <Button
              {...buttonProps}
              onClick={(event) => {
                if (!pending) onEdit(event.currentTarget);
              }}
            >
              Editar{ofPlan}
            </Button>
            {imagesButton}
            {canRemove && (
              <ConfirmDialog
                trigger={
                  <Button
                    {...buttonProps}
                    onClick={(event) => {
                      if (pending) event.preventDefault();
                    }}
                  >
                    {pending === "removing" ? "Removendo…" : "Remover"}
                    {ofPlan}
                  </Button>
                }
                title={`Remover a planta ${name}?`}
                description="Ela sai também da tabela atual, e as imagens dela são apagadas. Os negócios ligados continuam com o texto que já têm. Não é possível restaurar."
                confirmLabel="Remover"
                onConfirm={() => void run("removing", () => remove(plan), "Planta removida.", `a planta “${name}” foi removida`)}
                // The row may leave before the question finishes closing.
                headingRef={sectionRef}
              />
            )}
          </div>
        )}
      </div>
    </li>
  );
}

function Price({ plan: { price } }: { plan: FloorPlan }) {
  if (!price) return <p>Preço não informado</p>;
  const terms = termsText(price);
  return (
    <div className="tabular-nums">
      <p className="text-base font-semibold">R$ {formatMoney(price.price_cents)}</p>
      {terms && <p className="text-muted-foreground">{terms}</p>}
    </div>
  );
}

function Cover({ plan: { cover } }: { plan: FloorPlan }) {
  const image = cover?.versions[0];
  if (!image) return null;
  // The browser asks the storage directly: the image cache of Next would keep a copy.
  // eslint-disable-next-line @next/next/no-img-element
  return <img src={image.url} alt="" loading="lazy" className="h-24 w-32 shrink-0 rounded-md border object-contain" />;
}
