"use client";

import { useId, useImperativeHandle, useRef } from "react";
import { formatDay } from "@/components/shared/dates";
import { FieldProblem } from "@/components/shared/field-problem";
import { formatMoney } from "@/components/shared/money";
import { RadioField } from "@/components/shared/radio-field";
import { RecordBlock } from "@/components/shared/record-block";
import { dealUseOf } from "../../shared/fields";
import { mainFeatures } from "../../shared/format";
import { categoryLabels } from "../../shared/options";
import { useDevelopment, type Development, type FloorPlan } from "../api/use-developments";
import { availabilityLabels } from "./floor-plan-form";

type Choice = {
  plan: { id: string; name: string } | null;
  use: "residential" | "commercial" | null;
  type: string;
  price: { price_cents: number; expired_on: string | null } | null;
  is_unavailable: boolean;
};

const unknown = "ainda-nao-sei";

const expiredOn = ({ price_list: list }: Development) => (list?.state === "expired" && list.ends_on) || null;

function choiceOf(development: Development, plan: FloorPlan | undefined): Choice {
  const category = plan?.category ?? development.category;
  return {
    plan: plan ? { id: plan.id, name: plan.name } : null,
    use: dealUseOf(category),
    type: categoryLabels[category],
    price: plan?.price ? { price_cents: plan.price.price_cents, expired_on: expiredOn(development) } : null,
    is_unavailable: plan?.availability === "unavailable",
  };
}

function describe(plan: FloorPlan, expired: string | null) {
  const price = plan.price ? `R$ ${formatMoney(plan.price.price_cents)}` : "Preço não informado";
  return [
    mainFeatures(plan),
    plan.price && expired ? `${price} (tabela vencida em ${formatDay(expired)})` : price,
    availabilityLabels[plan.availability],
  ]
    .filter(Boolean)
    .join(" · ");
}

export function PlanChoice({
  developmentId,
  value,
  onChange,
  error,
  ref,
}: {
  developmentId: string;
  value: Choice | null;
  onChange: (choice: Choice) => void;
  error?: string;
  ref?: React.Ref<{ focus: () => void }>;
}) {
  const query = useDevelopment(developmentId);
  const areaRef = useRef<HTMLDivElement>(null);
  const problemId = useId();
  // Without the floor plans there is no choice to refuse, and the button still has to say why nothing was saved.
  const problem =
    error &&
    !query.data &&
    (query.isLoadingError ? "Para continuar, é preciso carregar as plantas." : "Espere as plantas carregarem.");
  useImperativeHandle(ref, () => ({
    focus: () => (areaRef.current?.querySelector<HTMLElement>('[role="radio"]') ?? areaRef.current)?.focus(),
  }));
  return (
    <div
      ref={areaRef}
      tabIndex={-1}
      role="group"
      aria-label="Plantas"
      aria-describedby={problem ? problemId : undefined}
      className="space-y-2"
    >
      <RecordBlock query={query} headingRef={areaRef} what="as plantas">
        {(development) => (
          <RadioField
            legend="Planta"
            options={[
              ...development.floor_plans.map((plan) => ({
                value: plan.id,
                label: plan.name,
                description: describe(plan, expiredOn(development)),
              })),
              { value: unknown, label: "Ainda não sei" },
            ]}
            value={value ? (value.plan?.id ?? unknown) : ""}
            onValueChange={(id) => onChange(choiceOf(development, development.floor_plans.find((plan) => plan.id === id)))}
            error={error}
          />
        )}
      </RecordBlock>
      {problem && <FieldProblem id={problemId}>{problem}</FieldProblem>}
    </div>
  );
}
