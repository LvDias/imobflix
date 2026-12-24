"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { PasswordField } from "@/components/shared/password-field";
import { ApiError } from "@/lib/api/client";
import { useDisableTwoFactor } from "../api/use-two-factor";
import { secondStepSchemas } from "./fields";
import { InlineForm } from "./inline-form";
import { SecondStepField, type CodeKind } from "./second-step-field";

export function TwoFactorDisable({
  isOnNow,
  onOff,
  onCancel,
}: {
  isOnNow: () => Promise<boolean>;
  onOff: () => void;
  onCancel: () => void;
}) {
  const [kind, setKind] = useState<CodeKind>("app");
  const [sending, setSending] = useState(false);
  const { mutateAsync, error } = useDisableTwoFactor();
  const { clearErrors, control, formState, handleSubmit, register, setValue } = useForm({
    resolver: zodResolver(secondStepSchemas[kind]),
    defaultValues: { current_password: "", code: "" },
  });
  const password = useWatch({ control, name: "current_password" });

  const submit = handleSubmit(async (values) => {
    setSending(true);
    try {
      await mutateAsync(values);
      toast.success("Verificação em duas etapas desativada.");
      onOff();
    } catch (failure) {
      if (failure instanceof ApiError && failure.status === 409 && !(await isOnNow())) onOff();
    } finally {
      setSending(false);
    }
  });

  return (
    <InlineForm
      alert={error && failureText(error)}
      pending={sending}
      submitLabel="Desativar verificação"
      pendingLabel="Desativando…"
      destructive
      onSubmit={submit}
      onCancel={onCancel}
    >
      <p className="text-sm">Sua conta ficará protegida só pela senha.</p>
      <FormField label="Senha atual" error={formState.errors.current_password?.message}>
        {(field) => (
          <PasswordField
            {...field}
            {...register("current_password")}
            value={password}
            autoComplete="current-password"
          />
        )}
      </FormField>
      <SecondStepField
        kind={kind}
        error={formState.errors.code?.message}
        input={register("code")}
        onKind={(next) => {
          setValue("code", "");
          clearErrors("code");
          setKind(next);
        }}
      />
    </InlineForm>
  );
}
