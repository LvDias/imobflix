"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { failureText } from "@/components/shared/failure-text";
import { QuietAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { PasswordField } from "@/components/shared/password-field";
import { passwordError } from "@/components/shared/password-rules";
import { ApiError } from "@/lib/api/client";
import { useChangePassword } from "../api/use-security";
import { currentPasswordSchema, refusedField } from "./fields";
import { InlineForm } from "./inline-form";
import { OpenFormButton } from "./open-form-button";
import type { Forms } from "./security-page";
import { SecurityRow } from "./security-row";
import { isUnderDialog, useFormFocus } from "./use-form-focus";

const schema = z.object({
  current_password: currentPasswordSchema,
  password: z.string().superRefine((password, context) => {
    const message = passwordError(password);
    if (message) context.addIssue({ code: "custom", message });
  }),
});

const unsureText =
  "Não deu para confirmar se a senha foi alterada. Para conferir, saia e entre com a senha nova. Se não funcionar, use a de antes.";

export function PasswordCard({ forms }: { forms: Forms }) {
  const { triggerRef, headingRef, close } = useFormFocus(forms);
  // An answer of this screen was lost: from then on "Senha incorreta." may be about the password of before. Out of the
  // form, because closing it settles nothing.
  const [isUnsure, setUnsure] = useState(false);
  useEffect(() => {
    const followAddress = () => {
      if (window.location.hash === "#senha") headingRef.current?.focus();
    };
    followAddress();
    window.addEventListener("hashchange", followAddress);
    return () => window.removeEventListener("hashchange", followAddress);
  }, [headingRef]);
  return (
    <SecurityRow id="senha" ref={headingRef} title="Senha" isHeld={forms.open === "password"}>
      <p className="text-sm text-muted-foreground">
        Seu acesso continua aberto aqui e será encerrado nos outros aparelhos.
      </p>
      {forms.open === "password" ? (
        <PasswordForm isUnsure={isUnsure} onUnsure={setUnsure} onClose={close} />
      ) : (
        <OpenFormButton ref={triggerRef} forms={forms} form="password">
          Alterar senha
        </OpenFormButton>
      )}
    </SecurityRow>
  );
}

function PasswordForm({
  isUnsure,
  onUnsure,
  onClose,
}: {
  isUnsure: boolean;
  onUnsure: (isUnsure: boolean) => void;
  onClose: () => void;
}) {
  const { mutateAsync, error, isPending } = useChangePassword();
  const { control, formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { current_password: "", password: "" },
  });
  const [currentPassword, password] = useWatch({ control, name: ["current_password", "password"] });

  const submit = handleSubmit(async (values) => {
    try {
      await mutateAsync(values);
      onUnsure(false);
      toast.success("Senha alterada. As outras sessões foram encerradas.");
      onClose();
    } catch (failure) {
      if (failure instanceof Error && isUnconfirmed(failure)) onUnsure(true);
      const refused = refusedField(failure);
      if (refused?.field === "current_password" || refused?.field === "password") {
        setError(refused.field, { message: refused.message }, { shouldFocus: !isUnderDialog() });
      }
    }
  });

  const isLost = error !== null && isUnconfirmed(error);
  const lostText = error instanceof ApiError ? unsureText : `Verifique sua conexão. ${unsureText}`;
  return (
    <InlineForm
      alert={isLost ? lostText : error && !refusedField(error) && failureText(error)}
      pending={isPending}
      submitLabel="Alterar senha"
      pendingLabel="Alterando…"
      onSubmit={submit}
      onCancel={onClose}
    >
      <QuietAlert>{isUnsure && !isLost && unsureText}</QuietAlert>
      <FormField label="Senha atual" error={formState.errors.current_password?.message}>
        {(field) => (
          <PasswordField
            {...field}
            {...register("current_password")}
            value={currentPassword}
            autoComplete="current-password"
          />
        )}
      </FormField>
      <FormField label="Nova senha" error={formState.errors.password?.message}>
        {(field) => (
          <PasswordField
            {...field}
            {...register("password")}
            value={password}
            autoComplete="new-password"
            showRules
          />
        )}
      </FormField>
    </InlineForm>
  );
}
