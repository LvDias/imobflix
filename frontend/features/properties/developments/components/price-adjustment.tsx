"use client";

import { Fragment, useId, useRef, useState } from "react";
import { useFormContext, useWatch } from "react-hook-form";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { Fold } from "@/components/shared/fold";
import { FormField } from "@/components/shared/form-field";
import { parseMoney } from "@/components/shared/money";
import { formatPercentage, parseAdjustment } from "@/components/shared/percentage";
import { Button } from "@/components/ui/button";
import { FieldError, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { counted } from "../../shared/format";
import type { FloorPlan } from "../api/use-developments";
import {
  adjustedPrice,
  adjustedKey,
  adjustmentChanges,
  adjustmentProblem,
  withChanges,
  type Adjusted,
  type FieldChange,
} from "../schemas/price-adjustment";
import { priceFields, type PriceListValues } from "../schemas/price-list";

const pathOf = ({ planId, field }: Pick<FieldChange, "planId" | "field">) => `prices.${planId}.${field}` as const;
const withPrice = (plans: FloorPlan[], prices: PriceListValues["prices"]) =>
  plans.filter(({ id }) => parseMoney(prices[id]?.price ?? ""));

// Kept by the form, which takes the adjustments back when it reads the list again.
export type AdjustmentState = {
  // The floor plans that are not ticked.
  left: string[];
  said: string;
  last?: { changes: FieldChange[]; left: string[]; adjusted: Adjusted };
};

export function PriceAdjustment({
  plans,
  adjustedRef,
  state: { left, said, last },
  onStateChange,
}: {
  plans: FloorPlan[];
  adjustedRef: React.RefObject<Adjusted>;
  state: AdjustmentState;
  onStateChange: (state: AdjustmentState) => void;
}) {
  const { formState, getValues, setValue, trigger } = useFormContext<PriceListValues>();
  const { isSubmitted, isSubmitting } = formState;
  const [isOpen, setIsOpen] = useState(false);
  const [percentage, setPercentage] = useState("");
  const [withTerms, setWithTerms] = useState(false);
  const [showsProblems, setShowsProblems] = useState(false);
  const lineRef = useRef<HTMLButtonElement>(null);
  const percentageRef = useRef<HTMLInputElement>(null);
  const allRef = useRef<HTMLButtonElement>(null);
  const problem = adjustmentProblem(percentage);

  function write(values: (Pick<FieldChange, "planId" | "field"> & { value: string })[]) {
    for (const { value, ...place } of values) setValue(pathOf(place), value, { shouldDirty: true });
    if (isSubmitted) void trigger(values.flatMap(({ planId }) => priceFields.map((field) => pathOf({ planId, field }))));
  }

  function apply() {
    if (isSubmitting) return;
    const prices = getValues("prices");
    const chosen = withPrice(plans, prices).filter(({ id }) => !left.includes(id));
    const share = parseAdjustment(percentage);
    if (problem || share === undefined || chosen.length === 0) {
      setShowsProblems(true);
      (problem ? percentageRef : allRef).current?.focus();
      return;
    }
    const changes = adjustmentChanges(prices, chosen.map(({ id }) => id), share, withTerms);
    write(changes.map(({ to, ...place }) => ({ ...place, value: to })));
    const again = changes.filter((change) => change.field === "price" && adjustedRef.current[adjustedKey(change)]?.last === change.from);
    const where =
      again.length === 0 || again.length === chosen.length
        ? `${again.length > 0 ? "sobre o anterior " : ""}em ${counted(chosen.length, "planta", "plantas")}`
        : `em ${chosen.length} plantas, em ${again.length} sobre o anterior`;
    onStateChange({
      // Another percentage starts with none, so that a second press does not adjust the same prices twice.
      left: plans.map(({ id }) => id),
      said: `Reajuste de ${share < 0 ? "-" : ""}${formatPercentage(Math.abs(share))}% aplicado ${where}. Falta salvar a tabela. Confira com a tabela da construtora antes de salvar.`,
      last: { changes, left, adjusted: adjustedRef.current },
    });
    adjustedRef.current = withChanges(adjustedRef.current, changes);
    setShowsProblems(false);
    setIsOpen(false);
    lineRef.current?.focus();
  }

  function undo() {
    if (isSubmitting || !last) return;
    const untouched = last.changes.filter((change) => getValues(pathOf(change)) === change.to);
    write(untouched.map(({ from, ...place }) => ({ ...place, value: from })));
    adjustedRef.current = last.adjusted;
    onStateChange({ left: last.left, said: "Último reajuste desfeito." });
    lineRef.current?.focus();
  }

  return (
    <div className="space-y-3">
      <Fold
        ref={lineRef}
        title="Reajustar por percentual"
        summary="Suba ou baixe vários preços de uma vez. Você confere antes de salvar."
        isOpen={isOpen}
        onToggle={() => setIsOpen(!isOpen)}
      >
        {isOpen && (
          <>
            <FormField
              label="Reajuste (%)"
              help="Exemplo: 3. Para diminuir, use o sinal de menos. Cada valor é arredondado para o centavo mais próximo."
              error={showsProblems && problem}
            >
              {/* Not the numeric keyboard: on some phones it has no minus sign. */}
              {(field) => (
                <Input
                  {...field}
                  ref={percentageRef}
                  value={percentage}
                  onChange={(event) => setPercentage(event.target.value)}
                  autoComplete="off"
                  className="tabular-nums"
                />
              )}
            </FormField>
            <CheckboxRow
              label="Reajustar também a entrada e a parcela"
              hint="Sem marcar, elas ficam como estão."
              checked={withTerms}
              onCheckedChange={(checked) => setWithTerms(checked === true)}
            />
            <Lines
              plans={plans}
              left={left}
              onLeftChange={(next) => onStateChange({ left: next, said, last })}
              share={problem ? undefined : parseAdjustment(percentage)}
              withTerms={withTerms}
              showsProblem={showsProblems}
              allRef={allRef}
            />
            <Button
              type="button"
              variant="outline"
              className="h-11 aria-disabled:opacity-50 md:h-9"
              aria-disabled={isSubmitting}
              onClick={apply}
            >
              Aplicar nos preços
            </Button>
          </>
        )}
      </Fold>
      <p role="status" className="text-sm empty:sr-only">
        {said}
      </p>
      {last && (
        <Button
          type="button"
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={isSubmitting}
          onClick={undo}
        >
          Desfazer reajuste
        </Button>
      )}
    </div>
  );
}

const beforeAndAfter = {
  price: ["Antes", "Depois"],
  down: ["Entrada antes", "Entrada depois"],
  installment: ["Parcela antes", "Parcela depois"],
};

function Lines({
  plans,
  left,
  onLeftChange,
  share,
  withTerms,
  showsProblem,
  allRef,
}: {
  plans: FloorPlan[];
  left: string[];
  onLeftChange: (left: string[]) => void;
  share: number | undefined;
  withTerms: boolean;
  showsProblem: boolean;
  allRef: React.Ref<HTMLButtonElement>;
}) {
  const errorId = useId();
  const { control } = useFormContext<PriceListValues>();
  const prices = useWatch({ control, name: "prices" });
  const lines = withPrice(plans, prices);
  const chosen = lines.filter(({ id }) => !left.includes(id)).map(({ id }) => id);
  const hasAll = chosen.length === lines.length;
  const hasProblem = showsProblem && chosen.length === 0;
  return (
    <FieldSet className="gap-2" aria-describedby={hasProblem ? errorId : undefined}>
      <FieldLegend variant="label" className="mb-0">
        Plantas
      </FieldLegend>
      <div>
        <Button
          ref={allRef}
          type="button"
          variant="outline"
          className="h-11 md:h-9"
          aria-describedby={hasProblem ? errorId : undefined}
          onClick={() => onLeftChange(hasAll ? lines.map(({ id }) => id) : [])}
        >
          {hasAll ? "Desmarcar todas" : "Marcar todas"}
        </Button>
      </div>
      {hasProblem && (
        <FieldError id={errorId} role={undefined}>
          Escolha pelo menos uma planta.
        </FieldError>
      )}
      <CheckboxList
        value={chosen}
        onChange={(next) => onLeftChange(plans.map(({ id }) => id).filter((id) => !next.includes(id)))}
        options={lines.map(({ id, name }) => {
          const now = prices[id];
          const next = share !== undefined && chosen.includes(id) ? adjustedPrice(now, share, withTerms) : undefined;
          return {
            id,
            label: (
              <span className="min-w-0 space-y-1 py-2 leading-snug">
                <span className="block font-semibold">{name}</span>{" "}
                {priceFields
                  .filter((field) => field === "price" || (withTerms && parseMoney(now[field]) !== undefined))
                  .map((field) => (
                    <Fragment key={field}>
                      <span className="flex flex-wrap gap-x-4 tabular-nums">
                        <span className="text-muted-foreground">
                          {beforeAndAfter[field][0]}: R$ {now[field]}
                        </span>{" "}
                        {next && (
                          <span>
                            {beforeAndAfter[field][1]}: R$ {next[field]}
                          </span>
                        )}
                      </span>{" "}
                    </Fragment>
                  ))}
              </span>
            ),
          };
        })}
      />
    </FieldSet>
  );
}
