"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { Button } from "@/components/ui/button";
import {
  developmentPath,
  noPlan,
  priceOfToday,
  unavailablePlan,
  unitInDescription,
  valueNotFilled,
} from "@/features/customers/shared/components/development-texts";
import { reais } from "@/features/customers/shared/components/history-text";
import type { ChosenPlan, DealOfUnit, DevelopmentSlots, FoundDevelopment } from "@/features/customers/shared/components/property-slots";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { ApiError } from "@/lib/api/client";
import { useDealWrites, type Deal } from "../api/use-deal";
import { DealForm, DealSheet, type DealFormProps } from "./deal-sheet";
import { EditButton } from "./edit-button";
import { useFailureReport } from "./failure-report";
import { quoted, useText, WhatChanges } from "./what-changes";

function dealOfUnit({ closed_on, id, linked_development: linked, loss_reason, version }: Deal): DealOfUnit | undefined {
  if (!linked?.floor_plan || linked.is_removed || linked.floor_plan.is_removed) return undefined;
  return {
    id,
    version,
    is_open: !closed_on && !loss_reason,
    is_closed: Boolean(closed_on),
    development_id: linked.id,
    floor_plan_id: linked.floor_plan.id,
    unit_id: linked.unit_id ?? null,
  };
}

export function DevelopmentLink({
  deal,
  slots,
  headingRef,
}: {
  deal: Deal;
  slots: DevelopmentSlots;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const control = useSheet(headingRef);
  const { canReadUnits } = usePropertyAccess();
  const { reload, update } = useDealWrites(deal.id);
  const withUnit = canReadUnits ? dealOfUnit(deal) : undefined;
  // Only the floor plan is missing: the search is skipped.
  const [start, setStart] = useState<FoundDevelopment | null>(null);
  const { closed_on, linked_development: linked } = deal;
  if (!linked && (closed_on || deal.linked_property || deal.is_link_unavailable)) return null;
  const plan = linked?.floor_plan;
  const lacksPlan = linked && !linked.is_removed && (!plan || plan.is_removed);

  function show(opener: HTMLElement, from: FoundDevelopment | null) {
    setStart(from);
    control.show(opener);
  }

  return (
    <div className="space-y-3 text-sm">
      {linked && (
        <div className="space-y-1">
          <h3 className="font-semibold">Empreendimento cadastrado</h3>
          {linked.is_removed ? (
            <p>O empreendimento ligado foi removido.</p>
          ) : (
            <>
              <p>
                <Link href={developmentPath(linked.id)} className="font-semibold text-primary underline wrap-anywhere">
                  {linked.name}
                </Link>
              </p>
              <p className="text-muted-foreground wrap-anywhere">{linked.developer_name}</p>
              <p className="wrap-anywhere">{plan?.is_removed ? "A planta ligada foi removida." : (plan?.name ?? noPlan)}</p>
            </>
          )}
          <PriceOfToday deal={deal} />
        </div>
      )}
      {withUnit && (
        <slots.Unit
          deal={withUnit}
          onChoose={(version, unit_id) => update(version, { unit_id })}
          onReload={async () => {
            const current = await reload();
            return current && dealOfUnit(current);
          }}
          headingRef={headingRef}
        />
      )}
      {!closed_on && (
        <div className="flex flex-wrap gap-2">
          {lacksPlan && (
            <Button variant="outline" className="h-11 md:h-9" onClick={(event) => show(event.currentTarget, linked)}>
              Escolher planta
            </Button>
          )}
          {linked ? (
            <>
              <EditButton label="Trocar" of="o empreendimento ligado" onClick={(event) => show(event.currentTarget, null)} />
              <Unlink deal={deal} headingRef={headingRef} />
            </>
          ) : (
            <Button variant="outline" className="h-11 md:h-9" onClick={(event) => show(event.currentTarget, null)}>
              Ligar a um empreendimento
            </Button>
          )}
        </div>
      )}
      {linked && (
        <div className="space-y-1 text-muted-foreground">
          <p>Estes dados são do negócio. Mudar o empreendimento depois não muda aqui.</p>
          <p>{unitInDescription}</p>
        </div>
      )}
      <DealSheet title={start ? "Escolher planta" : "Ligar a um empreendimento"} deal={deal} control={control}>
        {(props) => (
          <LinkForm {...props} start={start} slots={slots} onLinked={() => control.landOn(() => headingRef.current)} />
        )}
      </DealSheet>
    </div>
  );
}

function PriceOfToday({ deal }: { deal: Deal }) {
  const text = !deal.closed_on && !deal.loss_reason && priceOfToday(deal);
  return text && <p className="tabular-nums">{text}</p>;
}

function Unlink({ deal, headingRef }: { deal: Deal; headingRef: React.RefObject<HTMLHeadingElement | null> }) {
  const { update } = useDealWrites(deal.id);
  const report = useFailureReport(deal.id);

  async function unlink() {
    try {
      await update(deal.version, { development_id: null, floor_plan_id: null });
    } catch (error) {
      const current = await report(error);
      // Read again without it, the button is gone.
      if (current && !current.linked_development) headingRef.current?.focus();
      return;
    }
    toast.success("Empreendimento desligado.");
    headingRef.current?.focus();
  }

  return (
    <ConfirmDialog
      trigger={<EditButton label="Desligar" of="o empreendimento" />}
      title="Desligar este empreendimento?"
      description="O título e os valores continuam no negócio."
      confirmLabel="Desligar"
      destructive={false}
      onConfirm={() => void unlink()}
      headingRef={headingRef}
    />
  );
}

type LinkValues = { development: FoundDevelopment | null; choice: ChosenPlan | null };

function LinkForm({
  start,
  slots: { Plans, Search },
  onLinked,
  ...props
}: DealFormProps & { start: FoundDevelopment | null; slots: DevelopmentSlots; onLinked: () => void }) {
  const { deal } = props;
  const { update } = useDealWrites(deal.id);
  const form = useForm<LinkValues>({ defaultValues: { development: start, choice: null } });
  const { control, setFocus, setValue } = form;
  const [development, choice] = useWatch({ control, name: ["development", "choice"] });
  // Refused, the one it opened with goes back to the search, and from there any other may be chosen and changed.
  const [isGiven, setIsGiven] = useState(Boolean(start));
  const chosenRef = useRef<HTMLParagraphElement>(null);
  const afterRedraw = useAfterRedraw();

  useEffect(() => {
    if (start) chosenRef.current?.focus();
  }, [start]);

  function choose(next: FoundDevelopment | null) {
    form.clearErrors();
    setIsGiven(false);
    setValue("development", next, { shouldDirty: true });
    setValue("choice", null);
    afterRedraw(() => (next ? chosenRef.current?.focus() : setFocus("development")));
  }

  return (
    <DealForm
      {...props}
      form={form}
      recordId={deal.id}
      fieldNames={() => ({ development_id: "development", floor_plan_id: "choice" })}
      done="Empreendimento ligado ao negócio."
      saveLabel={start ? "Salvar" : "Ligar empreendimento"}
      pendingLabel={start ? "Salvando…" : "Ligando…"}
      save={async ({ choice, development }) => {
        if (!development || !choice) return;
        try {
          await update(deal.version, { development_id: development.id, floor_plan_id: choice.plan?.id ?? null });
        } catch (error) {
          // The development is refused in the search, where another one can be chosen.
          if (error instanceof ApiError && error.detail?.field === "development_id") choose(null);
          throw error;
        }
        onLinked();
      }}
    >
      <Controller
        control={control}
        name="development"
        rules={{ validate: (development) => Boolean(development) || "Escolha um empreendimento." }}
        // The error is read also while the search is not there: react-hook-form tells the field only of what it has read.
        render={({ field: { ref }, fieldState: { error } }) =>
          development ? <></> : <Search ref={ref} error={error?.message} onPick={choose} />
        }
      />
      {development && (
        <>
          <div className="space-y-2 text-sm">
            <p ref={chosenRef} tabIndex={-1}>
              Empreendimento
              <span className="block text-base font-semibold wrap-anywhere">{development.name}</span>
              <span className="text-muted-foreground wrap-anywhere">{development.developer_name}</span>
            </p>
            {!isGiven && (
              <Button variant="outline" type="button" className="h-11 md:h-9" onClick={() => choose(null)}>
                Escolher outro
              </Button>
            )}
          </div>
          <Controller
            control={control}
            name="choice"
            rules={{ validate: (choice) => Boolean(choice) || "Escolha a planta ou Ainda não sei." }}
            render={({ field: { onChange, ref, value }, fieldState }) => (
              <Plans
                ref={ref}
                developmentId={development.id}
                value={value}
                onChange={onChange}
                error={fieldState.error?.message}
              />
            )}
          />
          <p role="status" className="text-sm empty:sr-only">
            {choice?.is_unavailable && unavailablePlan}
          </p>
          {choice && <Changes deal={deal} development={development} choice={choice} />}
        </>
      )}
    </DealForm>
  );
}

function valueText(value: Deal["value_cents"], price: ChosenPlan["price"]) {
  if (!price) return undefined;
  if (typeof value !== "number") return valueNotFilled(price) || `Valor: ${reais(price.price_cents)}`;
  if (value === price.price_cents) return undefined;
  return `O valor do negócio continua ${reais(value)}. Na tabela, a planta está por ${reais(price.price_cents)}.`;
}

function Changes({ deal, development, choice }: { deal: Deal; development: FoundDevelopment; choice: ChosenPlan }) {
  // After it is saved the deal already has these: what is on the screen while the sheet closes stays as it was.
  const [from] = useState(deal);
  const { plan, price, type, use } = choice;
  // Copied from the floor plan that the deal leaves. One typed in the deal stays.
  const losesPlan = !plan && from.floor_plan && from.floor_plan === from.linked_development?.floor_plan?.name;
  const title = plan ? `${development.name}, ${plan.name}` : development.name;
  return (
    <WhatChanges
      value={valueText(from.value_cents, price)}
      changes={[
        { label: "Título", old: quoted(from.property_title), next: quoted(title) },
        { label: "Empreendimento", old: quoted(from.development), next: quoted(development.name) },
        ...(plan || losesPlan ? [{ label: "Planta", old: quoted(from.floor_plan), next: quoted(plan?.name) }] : []),
        { label: "Uso", old: useText(from.property_use), next: useText(use) },
        { label: "Tipo", old: from.property_type || "não informado", next: type },
      ]}
    />
  );
}
