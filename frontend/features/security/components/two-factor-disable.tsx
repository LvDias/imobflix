"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { FormField } from "@/components/shared/form-field";
import { PasswordField } from "@/components/shared/password-field";
import { ApiError } from "@/lib/api/client";
import { useDisableTwoFactor } from "../api/use-two-factor";
import { secondStepSchemas } from "./fields";
import { InlineForm } from "./inline-form";
import { SecondStepField, type CodeKind } from "./second-step-field";
import { CheckAgain } from "./check-again";
import { stillText, unsureText, type IsOnNow } from "./two-factor-doubt";

export function TwoFactorDisable({
  isOnNow,
  onOff,
  onCancel,
}: {
  isOnNow: IsOnNow;
  onOff: () => void;
  onCancel: () => void;
}) {
  const [kind, setKind] = useState<CodeKind>("app");
  const [sending, setSending] = useState(false);
  const [alert, setAlert] = useState<string>();
  const { mutateAsync } = useDisableTwoFactor();
  const { clearErrors, control, formState, handleSubmit, register, setValue } = useForm({
    resolver: zodResolver(secondStepSchemas[kind]),
    defaultValues: { current_password: "", code: "" },
  });
  const password = useWatch({ control, name: "current_password" });

  async function check() {
    const isOn = await isOnNow("off");
    if (isOn === undefined) return setAlert(unsureText.off);
    if (isOn) return setAlert(stillText.off);
    toast.success("Verificação em duas etapas desativada.");
    onOff();
  }

  const submit = handleSubmit(async (values) => {
    setAlert(undefined);
    setSending(true);
    try {
      await mutateAsync(values);
      toast.success("Verificação em duas etapas desativada.");
      onOff();
    } catch (failure) {
      if (!(failure instanceof Error)) return;
      if (isUnconfirmed(failure) || (failure instanceof ApiError && failure.status === 409)) await check();
      else setAlert(failureText(failure));
    } finally {
      setSending(false);
    }
  });

  return (
    <InlineForm
      alert={alert}
      secondary={alert === unsureText.off && <CheckAgain pending={sending} onPending={setSending} check={check} />}
      pending={sending}
      submitLabel="Desativar verificação"
      pendingLabel={alert === unsureText.off ? "Conferindo…" : "Desativando…"}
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
