"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert } from "lucide-react";
import { useRef } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { RowNote } from "@/components/shared/record-rows";
import { useAllMembers } from "@/features/customers/shared/api/use-members";
import { useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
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
      // Never the names.
      summary={due_on ? `Prazo ${formatDay(due_on)}` : "Sem prazo"}
      action={<EditButton of={section.title} onClick={(event) => edit.show(event.currentTarget)} />}
    >
      <RowNote text={late && "Atrasado"} />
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
  const chosen = useWatch({ control, name: "assignee_ids" });
  const inAgency = useIsInAgency();
  return (
    <DealForm
      {...props}
      form={form}
      recordId={deal.id}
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
      {inAgency && <AddedBrokers added={chosen.filter((id) => !deal.assignees.some((before) => before.id === id))} />}
      <Controller
        control={control}
        name="due_on"
        render={({ field }) => <DateField {...field} label="Prazo (opcional)" shortcuts error={errors.due_on?.message} />}
      />
    </DealForm>
  );
}

// Giving a deal does not give the record of its customers.
function AddedBrokers({ added }: { added: string[] }) {
  const { data: members } = useAllMembers();
  const canManage = useCanManagePrivacy();
  const names = (members ?? []).filter(({ id, role }) => role === "broker" && added.includes(id)).map(({ name }) => name);
  const joined = new Intl.ListFormat("pt-BR").format(names);
  const several = names.length > 1;
  return (
    <div role="status" className="space-y-2 text-sm wrap-anywhere empty:sr-only">
      {names.length > 0 && (
        <p>
          {joined} {several ? "vão" : "vai"} ver este negócio, com o nome e o WhatsApp dos clientes. O cadastro completo não vai
          junto, a menos que {several ? "já tenham" : `${joined} já tenha`} acesso a ele.
        </p>
      )}
      {names.length > 0 && canManage && <p>Para dar acesso, troque o responsável na ficha do cliente.</p>}
    </div>
  );
}
