"use client";

import { useRef } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { isFocusAround, useAfterRedraw } from "@/components/shared/focus-next";
import { unitName } from "@/components/shared/property-text";
import { RadioField } from "@/components/shared/radio-field";
import { RecordBlock } from "@/components/shared/record-block";
import { useSheet } from "@/components/shared/use-sheet";
import { Button } from "@/components/ui/button";
import { RecordForm, RecordSheet, type RecordFormProps } from "../../record/components/record-form";
import { usePlanUnits, useUnitOfDeal, useUnitPermissions, useUnitWrites, type Unit } from "../api/use-units";
import { situations, situationText } from "../unit-texts";
import { RenewForm, ReserveForm } from "./reservation-form";
import { AskButton, Situation, UnitButton, useUnitActions } from "./unit-actions";

type Deal = {
  id: string;
  version: number;
  // Neither closed nor lost.
  is_open: boolean;
  is_closed: boolean;
  development_id: string;
  floor_plan_id: string;
  unit_id: string | null;
};
type Props = {
  deal: Deal;
  onChoose: (version: number, unitId: string | null) => Promise<unknown>;
  onReload: () => Promise<Deal | undefined>;
  headingRef: React.RefObject<HTMLElement | null>;
};

const takenByAnother = "Reservada para outro negócio.";
const isTakenFrom = (dealId: string, { reservation, situation }: Unit) =>
  situation === "reserved" && reservation?.deal_id !== dealId;

export function DealUnit({ deal, onChoose, onReload, headingRef }: Props) {
  const control = useSheet(headingRef);
  const { unit_id } = deal;
  const label = unit_id ? "Trocar unidade" : "Escolher unidade";
  return (
    <div className="space-y-2">
      <h4 className="font-semibold">Unidade</h4>
      {unit_id ? <Linked key={unit_id} deal={deal} unitId={unit_id} headingRef={headingRef} /> : <p>Unidade não escolhida.</p>}
      {!deal.is_closed && (
        <>
          <Button variant="outline" className="h-11 md:h-9" onClick={(event) => control.show(event.currentTarget)}>
            {label}
          </Button>
          <RecordSheet title={label} record={deal} reload={onReload} editor={{ field: undefined, ...control }}>
            {(props) => <ChooseForm {...props} onChoose={onChoose} />}
          </RecordSheet>
        </>
      )}
    </div>
  );
}

function Linked({ deal, unitId, headingRef }: { deal: Deal; unitId: string; headingRef: Props["headingRef"] }) {
  const query = useUnitOfDeal(deal.development_id, unitId, deal.version);
  return (
    <RecordBlock query={query} headingRef={headingRef} what="a unidade">
      {(unit) => (unit.is_removed ? <p>A unidade ligada foi removida.</p> : <LinkedUnit deal={deal} unit={unit} />)}
    </RecordBlock>
  );
}

function LinkedUnit({ deal, unit }: { deal: Deal; unit: Unit }) {
  const { canReserve, canWrite } = useUnitPermissions();
  const { reload } = useUnitWrites(unit.development_id);
  const nameRef = useRef<HTMLParagraphElement>(null);
  const reserving = useSheet(nameRef);
  const renewing = useSheet(nameRef);
  const afterRedraw = useAfterRedraw();
  const actions = useUnitActions(unit, () =>
    afterRedraw(() => {
      if (isFocusAround(nameRef.current)) nameRef.current?.focus();
    }),
  );
  const { reservation, situation } = unit;
  const isTaken = isTakenFrom(deal.id, unit);
  // Also the one that expired and nobody answered yet.
  const isOwn = Boolean(reservation) && reservation?.deal_id === deal.id;
  const canStart = deal.is_open && situation !== "sold" && !isTaken && !isOwn;
  const record = { id: unit.id, unit };
  const reloadRecord = async (id: string) => {
    const now = await reload(id);
    return now && { id, unit: now };
  };

  return (
    <div className="space-y-2">
      <p ref={nameRef} tabIndex={-1} className="wrap-anywhere">
        {unitName(unit)}
      </p>
      {isTaken ? <p>{takenByAnother}</p> : <Situation unit={unit} />}
      <div className="flex flex-wrap gap-2 empty:hidden">
        {canReserve && canStart && (
          <UnitButton unit={unit} onClick={(event) => reserving.show(event.currentTarget)}>
            Reservar
          </UnitButton>
        )}
        {canReserve && isOwn && deal.is_open && (
          <UnitButton unit={unit} onClick={(event) => renewing.show(event.currentTarget)}>
            Renovar
          </UnitButton>
        )}
        {canReserve && isOwn && <AskButton unit={unit} action="release" actions={actions} headingRef={nameRef} />}
        {canWrite && deal.is_closed && situation !== "sold" && !isTaken && (
          <AskButton unit={unit} action="sell" actions={actions} headingRef={nameRef} />
        )}
      </div>
      <RecordSheet title="Reservar unidade" record={record} reload={reloadRecord} editor={{ field: undefined, ...reserving }}>
        {(props) => <ReserveForm {...props} dealId={deal.id} />}
      </RecordSheet>
      <RecordSheet title="Renovar reserva" record={record} reload={reloadRecord} editor={{ field: undefined, ...renewing }}>
        {(props) => <RenewForm {...props} />}
      </RecordSheet>
    </div>
  );
}

const none = "nenhuma";

function ChooseForm({ record: deal, onChoose, ...props }: RecordFormProps<Deal> & Pick<Props, "onChoose">) {
  const form = useForm({ defaultValues: { unit: deal.unit_id ?? none } });
  const query = usePlanUnits(deal.development_id, deal.floor_plan_id);
  const { refresh } = useUnitWrites(deal.development_id);
  const chosen = useWatch({ control: form.control, name: "unit" });
  const areaRef = useRef<HTMLDivElement>(null);
  const leaves = query.data?.find(({ id }) => id === deal.unit_id);
  const leavesReservation = chosen !== deal.unit_id && leaves?.situation === "reserved" && leaves.reservation?.deal_id === deal.id;

  return (
    <RecordForm
      {...props}
      form={form}
      onGone={() => void refresh()}
      fieldNames={{ unit_id: "unit" }}
      save={async ({ unit }) => {
        await onChoose(deal.version, unit === none ? null : unit);
        void refresh();
      }}
    >
      <div ref={areaRef} tabIndex={-1} role="group" aria-label="Unidades" className="space-y-4">
        <RecordBlock query={query} headingRef={areaRef} what="as unidades">
          {(units) => (
            <>
              {units.length === 0 && (
                <p className="text-sm">Nenhuma unidade nesta planta. Cadastre em Unidades, na página do empreendimento.</p>
              )}
              <Controller
                control={form.control}
                name="unit"
                render={({ field: { onChange, ...field }, fieldState }) => (
                  <RadioField
                    {...field}
                    legend="Unidade"
                    options={[
                      ...units.map((unit) => ({
                        value: unit.id,
                        label: unitName(unit),
                        description: optionText(deal.id, unit),
                        disabled: unit.situation === "sold",
                      })),
                      { value: none, label: "Nenhuma" },
                    ]}
                    error={fieldState.error?.message}
                    onValueChange={onChange}
                  />
                )}
              />
            </>
          )}
        </RecordBlock>
      </div>
      <p role="status" className="text-sm empty:sr-only">
        {leavesReservation && "A reserva da unidade anterior continua até alguém liberar."}
      </p>
    </RecordForm>
  );
}

function optionText(dealId: string, unit: Unit) {
  if (isTakenFrom(dealId, unit)) return takenByAnother;
  return [situations[unit.situation].label, situationText(unit)].filter(Boolean).join(". ");
}
