"use client";

import { noPlan, removedPlan } from "@/features/customers/shared/components/development-texts";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useRef } from "react";
import { useRecordDeals } from "../api/use-record-deals";
import type { FixedDevelopment } from "./new-deal-form";
import { CreateButton, DealsBlock, dealsSummary, useCanCreateDeals } from "./property-deals";

type Plan = {
  id: string;
  name: string;
  availability: "available" | "few_units" | "unavailable";
  price?: { price_cents: number } | null;
};
type DealDevelopment = {
  id: string;
  name: string;
  developer: { name: string };
  floor_plans: Plan[];
  price_list?: { state: string; ends_on?: string | null } | null;
};

function fixed({ developer, id, name, price_list: list }: DealDevelopment, plan?: Plan): FixedDevelopment {
  const expired_on = (list?.state === "expired" && list.ends_on) || null;
  return {
    id,
    name,
    developer_name: developer.name,
    plan: plan ? { id: plan.id, name: plan.name } : null,
    price: plan?.price ? { price_cents: plan.price.price_cents, expired_on } : null,
    list_expired_on: expired_on,
    is_unavailable: plan?.availability === "unavailable",
  };
}

// Without a plan it is the main action of the page: the plan may be chosen later, in the deal.
export function CreateDevelopmentDeal({ development, plan }: { development: DealDevelopment; plan?: Plan }) {
  return (
    useCanCreateDeals() && (
      <CreateButton development={fixed(development, plan)} of={plan?.name} variant={plan && "outline"} />
    )
  );
}

export function DevelopmentDeals({
  development,
  ...section
}: {
  id: string;
  title: string;
  development: DealDevelopment;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { data: deals } = useRecordDeals({ development_id: development.id });
  const canCreate = useCanCreateDeals();
  return (
    <RecordSection {...section} headingRef={headingRef} summary={deals && dealsSummary(deals)}>
      <DealsBlock
        record={{ development_id: development.id }}
        headingRef={headingRef}
        what="os negócios deste empreendimento"
        empty="Nenhum negócio com este empreendimento."
        create={canCreate && <CreateButton development={fixed(development)} variant="outline" />}
        noteOf={({ linked_floor_plan_id: id, has_removed_floor_plan }) =>
          development.floor_plans.find((plan) => plan.id === id)?.name ?? (has_removed_floor_plan ? removedPlan : noPlan)
        }
      />
    </RecordSection>
  );
}
