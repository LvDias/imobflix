"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { useAllMembers } from "../api/use-members";
import { useIsInAgency } from "../api/use-ownership";
import { followUpSchema } from "../schemas/follow-up";
import type { FollowUpValues } from "./follow-up-form";
import type { FollowUp } from "./follow-ups";
import { isChanged, isGone } from "./is-gone";
import { MemberPicker } from "./member-picker";

export function HandOverForm({
  followUp: { id: recordId, action, due_on, due_time, contact, deal },
  onSave,
  onSaved,
  onKept,
  onGone,
}: {
  followUp: FollowUp;
  onSave: (values: FollowUpValues) => Promise<unknown>;
  onSaved: (name: string) => void;
  // As in `CompletionForm`.
  onKept: () => Promise<unknown>;
  onGone: (error: unknown) => Promise<void>;
}) {
  const { data: members = [] } = useAllMembers();
  const inAgency = useIsInAgency();
  const whoCan = deal
    ? "Só quem já é responsável por este negócio, ou administra a conta."
    : "Só quem já vê este cliente.";
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(undefined, { recordId });
  const form = useForm({
    resolver: zodResolver(followUpSchema.pick({ assignee_id: true })),
    defaultValues: { assignee_id: "" },
  });
  const { control, formState } = form;

  const submit = form.handleSubmit(async ({ assignee_id }) => {
    setFailure(undefined);
    try {
      await onSave({
        action,
        due_on,
        due_time: due_time ?? null,
        assignee_id,
        contact_id: contact.id,
        deal_id: deal?.id ?? null,
      });
    } catch (error) {
      if (isChanged(error)) void onKept();
      if (isGone(error)) {
        saidLate.answered();
        await onGone(error);
      } else if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    onSaved(members.find(({ id }) => id === assignee_id)?.name ?? "");
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} />}
      <Controller
        control={control}
        name="assignee_id"
        render={({ field }) => (
          <MemberPicker
            ref={field.ref}
            legend="Passar para"
            help={inAgency ? whoCan : undefined}
            value={field.value}
            onChange={field.onChange}
            error={formState.errors.assignee_id?.message}
          />
        )}
      />
      <FormSheetFooter dirty={formState.isDirty} pending={formState.isSubmitting} />
    </form>
  );
}
