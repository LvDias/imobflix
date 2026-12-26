"use client";

import Link from "next/link";
import { useId, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import type { AccountKind } from "@/components/shared/account-kind";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, isTermsOutdated, maybeDone } from "@/components/shared/failure-text";
import { FormSheet, FormSheetFooter, useLateFailure, useSheetPlace } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { LeaveDialog } from "@/components/shared/leave-dialog";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { ApiError } from "@/lib/api/client";
import { useReloadPeople, useRemoveMember, useUpdateMember, type Member } from "../api/use-people";
import { ActionFailure } from "./action-failure";
import { acceptsFinanceGrant, roleOptions } from "./roles";

type ManageProps = {
  member: Member;
  kind: AccountKind;
  isOwner: boolean;
  canRemoveFromAgency: boolean;
  listHeadingRef: React.RefObject<HTMLHeadingElement | null>;
};

export function ManageMemberSheet({ member, kind, isOwner, canRemoveFromAgency, listHeadingRef }: ManageProps) {
  const [open, setOpen] = useState(false);
  const memberGone = useRef(false);
  return (
    <FormSheet
      trigger={
        <Button variant="outline" className="h-11 shrink-0 md:h-9" aria-label={`Gerenciar ${member.name}`}>
          Gerenciar
        </Button>
      }
      title={member.name}
      noticeName="Gerenciar pessoa"
      description="A mudança vale imediatamente."
      open={open}
      onOpenChange={setOpen}
      onCloseAutoFocus={(event) => {
        if (!memberGone.current) return;
        event.preventDefault();
        listHeadingRef.current?.focus();
      }}
    >
      <ManageForm
        member={member}
        kind={kind}
        isOwner={isOwner}
        canRemoveFromAgency={canRemoveFromAgency}
        listHeadingRef={listHeadingRef}
        onClose={() => setOpen(false)}
        onGone={() => {
          memberGone.current = true;
        }}
      />
    </FormSheet>
  );
}

function ManageForm({
  member,
  kind,
  isOwner,
  canRemoveFromAgency,
  listHeadingRef,
  onClose,
  onGone,
}: ManageProps & { onClose: () => void; onGone: () => void }) {
  const checkboxId = useId();
  const placeOf = useSheetPlace();
  const saidLate = useLateFailure(undefined, { recordId: member.id });
  const saidRemovalLate = useLateFailure(undefined, { recordId: `${member.id}-removal` });
  // The question gives the focus back to its button as it closes: a refusal shown before that would lose it.
  const [closingQuestion, setClosingQuestion] = useState(false);
  const reload = useReloadPeople();
  const update = useUpdateMember(member.id);
  const remove = useRemoveMember(member.id);
  // The list may be read again behind the sheet, which keeps what it opened with.
  const [shown] = useState({ role: member.role, finance_granted: member.finance_granted });
  const { control, formState, handleSubmit, reset } = useForm({ defaultValues: shown });
  const role = useWatch({ control, name: "role" });
  const canGrantFinance = isOwner && acceptsFinanceGrant(role);
  const busy = update.isPending || update.isSuccess || remove.isPending || remove.isSuccess;
  const error = update.error ?? remove.error;
  // The last person who can answer a request to erase keeps the role.
  const holdsRequests = kind === "agency" && update.error instanceof ApiError && update.error.detail?.code === "refused";

  // A late answer must not close a sheet opened after this one was discarded.
  const close = () => {
    if (placeOf() !== "closed") onClose();
  };
  const fail = (failure: unknown, said: typeof saidLate) => {
    if (failure instanceof ApiError && failure.status === 404) {
      saidLate.answered();
      saidRemovalLate.answered();
      toast.error("Esta pessoa já não faz parte da conta.");
      onGone();
      close();
    } else if (failure instanceof ApiError && failure.status === 403 && !isTermsOutdated(failure)) {
      toast.error(failureText(failure));
      close();
    } else {
      if (failure instanceof ApiError && failure.detail?.code === "refused") reset();
      said(failure);
    }
  };

  const save = (event: React.FormEvent) => handleSubmit(async (values) => {
    if (busy) return;
    remove.reset();
    try {
      await update.mutateAsync({
        role: values.role,
        finance_granted: canGrantFinance ? values.finance_granted : undefined,
        shown,
      });
    } catch (failure) {
      return fail(failure, saidLate);
    }
    saidLate.answered();
    toast.success("Papel alterado.");
    close();
  })(event);

  const removeMember = async () => {
    if (busy) return;
    update.reset();
    try {
      await remove.mutateAsync(undefined);
    } catch (failure) {
      return fail(failure, saidRemovalLate);
    }
    saidRemovalLate.answered();
    toast.success(`${member.name} não faz mais parte da conta.`);
    onGone();
    close();
  };

  return (
    <>
      {error && !closingQuestion && (
        <ActionFailure
          error={error}
          unconfirmed={maybeDone(error, "a mudança foi feita", "confira em Membros antes de repetir")}
          onReload={() => {
            reload();
            onClose();
          }}
        >
          {holdsRequests && (
            <Link href="/clientes/apagamentos" className="inline-flex min-h-11 items-center underline md:min-h-0">
              Ver pedidos
            </Link>
          )}
        </ActionFailure>
      )}
      <form noValidate method="post" onSubmit={(event) => void save(event)} className="space-y-6">
        <Controller
          control={control}
          name="role"
          render={({ field: { onChange, ...props } }) => (
            <RadioField
              {...props}
              legend="Papel"
              options={roleOptions(kind, isOwner, member.role)}
              onValueChange={onChange}
            />
          )}
        />
        {canGrantFinance && (
          <Controller
            control={control}
            name="finance_granted"
            render={({ field: { value, onChange, ...props } }) => (
              <Label htmlFor={checkboxId} className="min-h-11 font-normal">
                <Checkbox
                  {...props}
                  id={checkboxId}
                  checked={value}
                  onCheckedChange={(checked) => onChange(checked === true)}
                />
                Pode ver o financeiro
              </Label>
            )}
          />
        )}
        <div className="border-t pt-6">
          {kind === "agency" && canRemoveFromAgency ? (
            <RemovalLink memberId={member.id} dirty={formState.isDirty} busy={busy} onClose={onClose} />
          ) : kind === "agency" ? (
            <p className="text-sm text-muted-foreground">Ainda não é possível remover pessoas de uma imobiliária.</p>
          ) : (
            <ConfirmDialog
              trigger={
                <Button type="button" variant="destructive" className="h-11 w-full" aria-disabled={busy}>
                  {remove.isPending ? "Removendo…" : "Remover da conta"}
                </Button>
              }
              title={`Remover ${member.name}?`}
              description="A pessoa perde o acesso imediatamente. O que ela registrou continua na conta."
              confirmLabel="Remover membro"
              onConfirm={() => {
                setClosingQuestion(true);
                void removeMember();
              }}
              onClosed={() => setClosingQuestion(false)}
              headingRef={listHeadingRef}
            />
          )}
        </div>
        <FormSheetFooter dirty={formState.isDirty} pending={busy} pendingLabel={remove.isIdle ? "Salvando…" : "Salvar"} />
      </form>
    </>
  );
}

// The page of the removal takes the place of the sheet, and of the role that was not saved.
function RemovalLink({
  memberId,
  dirty,
  busy,
  onClose,
}: {
  memberId: string;
  dirty: boolean;
  busy: boolean;
  onClose: () => void;
}) {
  const linkRef = useRef<HTMLAnchorElement>(null);
  const discards = useRef(false);
  const [asking, setAsking] = useState(false);
  return (
    <>
      <Button asChild variant="outline" className="h-11 w-full text-destructive aria-disabled:opacity-50">
        <Link
          ref={linkRef}
          href={`/configuracoes/membros/${memberId}/remover`}
          aria-disabled={busy}
          onClick={(event) => {
            if (!busy && (!dirty || discards.current)) return onClose();
            event.preventDefault();
            if (!busy) setAsking(true);
          }}
        >
          Remover da imobiliária
        </Link>
      </Button>
      <LeaveDialog
        open={asking}
        onStay={() => setAsking(false)}
        onLeave={() => {
          setAsking(false);
          discards.current = true;
          linkRef.current?.click();
        }}
        fallbackFocus={linkRef}
        title="Descartar a mudança?"
        description="O papel que você escolheu não foi salvo e será perdido."
        leaveLabel="Descartar"
      />
    </>
  );
}
