"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert } from "lucide-react";
import { useRef } from "react";
import { Controller, useForm } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { formatDay } from "@/features/customers/shared/components/dates";
import { MemberPicker } from "@/features/customers/shared/components/member-picker";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { Value, Values } from "@/features/customers/shared/components/values";
import { useDealWrites, type Deal } from "../api/use-deal";
import { peopleSchema } from "../schemas/deal";
import { DealForm, DealSheet, type DealFormProps } from "./deal-sheet";
import { EditButton } from "./edit-button";
import { useSheet } from "@/features/customers/shared/components/use-sheet";

type Section = { id: string; title: string; deal: Deal };

export function PeopleSection({ deal, ...section }: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const edit = useSheet(headingRef);
  const { assignees, due_on, closed_on, loss_reason } = deal;
  const late = due_on && !closed_on && !loss_reason && due_on < businessDate();
  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      action={<EditButton of={section.title} onClick={(event) => edit.show(event.currentTarget)} />}
    >
      <Values>
        <Value label="Responsáveis">
          {assignees.map(({ name }) => name).join(", ") || <span className="text-muted-foreground">Sem responsável</span>}
        </Value>
        <Value label="Prazo">
          {due_on ? (
            <span className="flex flex-wrap items-center gap-x-2">
              <time dateTime={due_on}>{formatDay(due_on)}</time>
              {late && (
                <span className="inline-flex items-center gap-1 font-semibold text-destructive">
                  <CircleAlert className="size-4" aria-hidden />
                  Atrasado
                </span>
              )}
            </span>
          ) : (
            <span className="text-muted-foreground">Sem prazo</span>
          )}
        </Value>
      </Values>
      <DealSheet title={`Editar ${section.title}`} deal={deal} control={edit}>
        {(props) => <PeopleForm {...props} />}
      </DealSheet>
    </RecordSection>
  );
}

function PeopleForm(props: DealFormProps) {
  const { deal } = props;
  const { update } = useDealWrites(deal.id);
  const form = useForm({
    resolver: zodResolver(peopleSchema),
    defaultValues: { assignee_ids: deal.assignees.map(({ id }) => id), due_on: deal.due_on ?? "" },
  });
  const { control, formState } = form;
  const { dirtyFields, errors } = formState;
  return (
    <DealForm
      {...props}
      form={form}
      save={({ assignee_ids, due_on }) =>
        update(deal.version, {
          assignee_ids: dirtyFields.assignee_ids ? assignee_ids : undefined,
          due_on: dirtyFields.due_on ? due_on || null : undefined,
        })
      }
    >
      <Controller
        control={control}
        name="assignee_ids"
        render={({ field: { ref, value, onChange } }) => (
          <MemberPicker
            several
            ref={ref}
            legend="Responsáveis"
            value={value}
            onChange={onChange}
            error={errors.assignee_ids?.message}
          />
        )}
      />
      <Controller
        control={control}
        name="due_on"
        render={({ field }) => <DateField {...field} label="Prazo (opcional)" shortcuts error={errors.due_on?.message} />}
      />
    </DealForm>
  );
}
