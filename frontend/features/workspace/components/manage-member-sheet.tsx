"use client";

import { useId, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { FormSheet } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { ApiError } from "@/lib/api/client";
import { useReloadPeople, useRemoveMember, useUpdateMember, type Member } from "../api/use-people";
import { ActionFailure } from "./action-failure";
import { acceptsFinanceGrant, roleOptions } from "./roles";

type ManageProps = { member: Member; isOwner: boolean; listHeadingRef: React.RefObject<HTMLHeadingElement | null> };

export function ManageMemberSheet({ member, isOwner, listHeadingRef }: ManageProps) {
  const [open, setOpen] = useState(false);
  const memberGone = useRef(false);
  return (
    <FormSheet
      trigger={
        <Button variant="outline" className="h-11 w-full md:h-9 md:w-auto" aria-label={`Gerenciar ${member.name}`}>
          Gerenciar
        </Button>
      }
      title={member.name}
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
        isOwner={isOwner}
        listHeadingRef={listHeadingRef}
        onClose={() => setOpen(false)}
        onGone={() => {
          memberGone.current = true;
          setOpen(false);
        }}
      />
    </FormSheet>
  );
}

function ManageForm({
  member,
  isOwner,
  listHeadingRef,
  onClose,
  onGone,
}: ManageProps & { onClose: () => void; onGone: () => void }) {
  const checkboxId = useId();
  const reload = useReloadPeople();
  const update = useUpdateMember(member.id);
  const remove = useRemoveMember(member.id);
  const { control, handleSubmit } = useForm({
    defaultValues: { role: member.role, finance_granted: member.finance_granted },
  });
  const role = useWatch({ control, name: "role" });
  const canGrantFinance = isOwner && acceptsFinanceGrant(role);
  const busy = update.isPending || update.isSuccess || remove.isPending || remove.isSuccess;
  const error = update.error ?? remove.error;

  const fail = (failure: unknown) => {
    if (!(failure instanceof ApiError)) return;
    if (failure.status === 404) {
      toast.error("Esta pessoa já não faz parte da conta.");
      onGone();
    }
    if (failure.status === 403) {
      toast.error(failureText(failure));
      onClose();
    }
  };

  const save = handleSubmit(async (values) => {
    if (busy) return;
    remove.reset();
    try {
      await update.mutateAsync({
        role: values.role,
        finance_granted: canGrantFinance ? values.finance_granted : undefined,
      });
    } catch (failure) {
      return fail(failure);
    }
    toast.success("Papel alterado.");
    onClose();
  });

  const removeMember = async () => {
    if (busy) return;
    update.reset();
    try {
      await remove.mutateAsync(undefined);
    } catch (failure) {
      return fail(failure);
    }
    toast.success(`${member.name} não faz mais parte da conta.`);
    onGone();
  };

  return (
    <>
      {error && (
        <ActionFailure
          error={error}
          onReload={() => {
            reload();
            onClose();
          }}
        />
      )}
      <form noValidate method="post" onSubmit={save} className="space-y-6">
        <Controller
          control={control}
          name="role"
          render={({ field: { onChange, ...props } }) => (
            <RadioField
              {...props}
              legend="Papel"
              options={roleOptions(isOwner, member.role)}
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
        <SubmitButton pending={busy} pendingLabel={remove.isIdle ? "Salvando…" : "Salvar"}>
          Salvar
        </SubmitButton>
      </form>
      <div className="border-t pt-6">
        <ConfirmDialog
          trigger={
            <Button variant="destructive" className="h-11 w-full" aria-disabled={busy}>
              {remove.isPending ? "Removendo…" : "Remover da conta"}
            </Button>
          }
          title={`Remover ${member.name}?`}
          description="A pessoa perde o acesso imediatamente. O que ela registrou continua na conta."
          confirmLabel="Remover membro"
          onConfirm={() => void removeMember()}
          headingRef={listHeadingRef}
        />
      </div>
    </>
  );
}
