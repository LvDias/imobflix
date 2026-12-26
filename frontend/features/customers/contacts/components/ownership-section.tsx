"use client";

import { useLayoutEffect, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { FormSheetFooter, useLateFailure, useLeavingSheet, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { useAllMembers } from "@/features/customers/shared/api/use-members";
import { useOwnershipWrites, whoGainsAccess, whoLosesAccess } from "@/features/customers/shared/api/use-ownership";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
import { MemberName, MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import { MemberPicker } from "@/features/customers/shared/components/member-picker";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { Value, Values } from "@/features/customers/shared/components/values";
import { ApiError } from "@/lib/api/client";
import type { Contact } from "../api/use-contacts";
import { OwnershipRequestPart } from "./ownership-request";
import { repeatedNoticeId } from "./repeated-notice";
import { SectionSheet, type SectionFormProps } from "./section-form";

export function OwnershipSection({ id, title, contact }: { id: string; title: string; contact: Contact }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const changing = useSheet(headingRef);
  const canManage = useCanManagePrivacy();
  const { origin } = contact;
  if (!origin) return null;
  const action = origin.assignee_id ? "Trocar responsável" : "Escolher responsável";
  return (
    <RecordSection
      id={id}
      title={title}
      headingRef={headingRef}
      action={
        canManage && (
          <Button variant="outline" className="h-11 md:h-9" onClick={(event) => changing.show(event.currentTarget)}>
            {action}
          </Button>
        )
      }
    >
      <MemberNamesFailure focusTitle={() => headingRef.current?.focus()} />
      <Values>
        <Value label="Quem trouxe">{origin.owner_id ? <MemberName id={origin.owner_id} /> : "Da imobiliária"}</Value>
        <Value label="Responsável">
          {origin.assignee_id ? (
            <MemberName id={origin.assignee_id} />
          ) : (
            <span className="text-muted-foreground">Sem responsável</span>
          )}
        </Value>
      </Values>
      <OwnershipRequestPart contact={contact} origin={origin} headingRef={headingRef} />
      <SectionSheet title={action} contact={contact} {...changing.sheet}>
        {(props) => (
          <AssigneeForm
            {...props}
            onShowRepeated={() => {
              changing.landOn(() => shownElement(`#${repeatedNoticeId}`));
              changing.sheet.onOpenChange(false);
            }}
          />
        )}
      </SectionSheet>
    </RecordSection>
  );
}

function AssigneeForm({ contact, onSaved, onReload, onShowRepeated }: SectionFormProps & { onShowRepeated: () => void }) {
  const { data: members } = useAllMembers();
  const { assign, readAgain } = useOwnershipWrites();
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(undefined, { recordId: contact.id });
  const rereadAfter = useRereadAfterDoubt(() => readAgain(contact.id));
  const leaving = useLeavingSheet();
  const stays = useRef(true);
  const [reading, setReading] = useState(false);
  useLayoutEffect(() => {
    stays.current = !leaving;
    return () => {
      stays.current = false;
    };
  }, [leaving]);
  const before = contact.origin?.assignee_id ?? "";
  const form = useForm({ defaultValues: { assignee_id: before } });
  const after = useWatch({ control: form.control, name: "assignee_id" });
  const { errors, isDirty, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async ({ assignee_id }) => {
    if (!members) return;
    if (assignee_id === before) return onSaved();
    setFailure(undefined);
    try {
      await assign(contact, assignee_id || null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) void readAgain(contact.id);
      rereadAfter(error);
      if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success("Responsável alterado.");
    onSaved();
  });
  async function showRepeated() {
    if (reading) return;
    setReading(true);
    await readAgain(contact.id);
    setReading(false);
    if (stays.current) onShowRepeated();
  }

  const refused = failure instanceof ApiError && failure.status === 409 && failure.detail?.code === "refused";

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && (
        <SaveFailure error={failure} onReload={onReload}>
          {refused && (
            <Button
              type="button"
              variant="outline"
              className="mt-2 h-11 text-foreground aria-disabled:opacity-50 md:h-9"
              aria-disabled={reading}
              onClick={() => void showRepeated()}
            >
              Ver cadastro repetido
            </Button>
          )}
        </SaveFailure>
      )}
      <Controller
        control={form.control}
        name="assignee_id"
        render={({ field }) => (
          <MemberPicker
            ref={field.ref}
            legend="Responsável"
            nobody="Sem responsável"
            value={field.value}
            onChange={(id) => {
              field.onChange(id);
              form.clearErrors("assignee_id");
            }}
            error={errors.assignee_id?.message}
          />
        )}
      />
      <div role="status" className="space-y-2 text-sm wrap-anywhere empty:sr-only">
        {members && after !== before && (
          <Consequences
            ownerId={contact.origin?.owner_id}
            before={before}
            after={after}
            members={members}
            endsRequest={contact.origin?.open_request?.to === "broker"}
          />
        )}
      </div>
      <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
    </form>
  );
}

function Consequences({
  ownerId,
  before,
  after,
  members,
  endsRequest,
}: {
  ownerId: string | null | undefined;
  before: string;
  after: string;
  members: Parameters<typeof whoLosesAccess>[1];
  endsRequest: boolean;
}) {
  const loses = whoLosesAccess({ owner_id: ownerId, before, after }, members);
  const gains = whoGainsAccess({ owner_id: ownerId, after }, members);
  return (
    <>
      <p>Quem trouxe o cliente não muda. Os negócios continuam com os responsáveis de cada um.</p>
      {loses && (
        <p>
          <strong className="font-semibold">{loses.name} deixa de ver este cliente.</strong> Continua vendo os negócios de que
          cuida, mas perde os follow-ups sem negócio, que ficam sem responsável.
        </p>
      )}
      {endsRequest && (
        <p>
          O pedido para passar o cliente para <MemberName id={before} /> é cancelado.
        </p>
      )}
      {gains && <p>{gains.name} passa a ver o cadastro.</p>}
    </>
  );
}
