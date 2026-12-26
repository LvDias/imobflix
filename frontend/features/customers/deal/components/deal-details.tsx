"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Hourglass } from "lucide-react";
import { useRef } from "react";
import { Controller, useForm } from "react-hook-form";
import { z } from "zod";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { Badge } from "@/components/ui/badge";
import { useLabels } from "@/features/customers/shared/api/use-labels";
import { reachablePhone } from "@/features/customers/shared/api/use-lost-participants";
import type { Stage } from "@/features/customers/shared/api/use-stages";
import { HeldBadge } from "@/features/customers/shared/components/hold";
import { LabelBadges } from "@/features/customers/shared/components/label-badge";
import { LabelPicker } from "@/features/customers/shared/components/label-picker";
import { ReachLinks } from "@/features/customers/shared/components/reach-links";
import { useDealWrites, type Deal, type DealParty } from "../api/use-deal";
import { DealForm, DealSheet, type DealFormProps } from "./deal-sheet";
import { EditButton } from "./edit-button";
import { useSheet } from "@/features/customers/shared/components/use-sheet";

const labelsSchema = z.object({ labels: z.array(z.string()) });

export function DealDetails({ deal, customer, stage }: { deal: Deal; customer: DealParty | undefined; stage: Stage | undefined }) {
  const { is_late, labels, stopped_days } = deal;
  const phone = customer && reachablePhone(customer);
  const editRef = useRef<HTMLButtonElement>(null);
  const edit = useSheet(editRef);
  return (
    <div className="space-y-2">
      {customer && phone && (
        <div className="space-y-2">
          <p className="text-sm tabular-nums">{formatInternationalPhone(phone)}</p>
          <ReachLinks name={customer.name} phone={phone} />
        </div>
      )}
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
        {stage && (
          <Badge variant="outline" className="max-w-full shrink">
            <span className="sr-only">Etapa: </span>
            <span className="truncate large-text:whitespace-normal">{stage.name}</span>
          </Badge>
        )}
        {is_late && (
          <span className="inline-flex items-center gap-1 font-semibold text-destructive">
            <CircleAlert className="size-4" aria-hidden />
            Atrasado
          </span>
        )}
        {typeof stopped_days === "number" && (
          <span className="inline-flex items-center gap-1 font-semibold text-warning">
            <Hourglass className="size-4" aria-hidden />
            Parado há {stopped_days} {stopped_days === 1 ? "dia" : "dias"}
          </span>
        )}
        <HeldBadge until={deal.hold?.until} />
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <LabelBadges labels={labels} />
        <EditButton
          ref={editRef}
          label="Editar etiquetas"
          of="do negócio"
          onClick={(event) => edit.show(event.currentTarget)}
        />
      </div>
      <DealSheet title="Editar etiquetas" deal={deal} control={edit}>
        {(props) => <LabelsForm {...props} />}
      </DealSheet>
    </div>
  );
}

function LabelsForm(props: DealFormProps) {
  const { deal } = props;
  const { changeLabels } = useDealWrites(deal.id);
  const query = useLabels();
  const saved = deal.labels.map(({ id }) => id);
  const form = useForm({ resolver: zodResolver(labelsSchema), defaultValues: { labels: saved } });
  return (
    <DealForm
      {...props}
      form={form}
      recordId={deal.id}
      save={async ({ labels }) => {
        // Leaves out what was deleted meanwhile, but only a list that arrived can tell.
        const exists = (id: string) => !query.data || query.data.some((label) => label.id === id);
        const add = labels.filter((id) => !saved.includes(id) && exists(id));
        const remove = saved.filter((id) => !labels.includes(id));
        if (add.length + remove.length > 0) await changeLabels({ add, remove });
      }}
    >
      <Controller
        control={form.control}
        name="labels"
        render={({ field: { value, onChange } }) => <LabelPicker query={query} value={value} onChange={onChange} />}
      />
    </DealForm>
  );
}
