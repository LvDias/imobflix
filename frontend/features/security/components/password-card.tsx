"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { failureText } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { PasswordField } from "@/components/shared/password-field";
import { passwordError } from "@/components/shared/password-rules";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useChangePassword } from "../api/use-security";
import { currentPasswordSchema, refusedField } from "./fields";
import { buttonClass, InlineForm } from "./inline-form";
import type { Forms } from "./security-page";
import { isUnderDialog, useFormFocus } from "./use-form-focus";

const schema = z.object({
  current_password: currentPasswordSchema,
  password: z.string().superRefine((password, context) => {
    const message = passwordError(password);
    if (message) context.addIssue({ code: "custom", message });
  }),
});

export function PasswordCard({ forms }: { forms: Forms }) {
  const { triggerRef, headingRef, close } = useFormFocus(forms);
  useEffect(() => {
    if (window.location.hash === "#senha") headingRef.current?.focus();
  }, [headingRef]);
  return (
    <Card className="gap-4 p-4">
      <h2 id="senha" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        Senha
      </h2>
      <p className="text-sm text-muted-foreground">
        Seu acesso continua aberto aqui e será encerrado nos outros aparelhos.
      </p>
      {forms.open === "password" ? (
        <PasswordForm onClose={close} />
      ) : (
        <div>
          <Button
            ref={triggerRef}
            variant="outline"
            className={buttonClass}
            disabled={forms.locked}
            onClick={() => forms.show("password")}
          >
            Alterar senha
          </Button>
        </div>
      )}
    </Card>
  );
}

function PasswordForm({ onClose }: { onClose: () => void }) {
  const { mutateAsync, error, isPending } = useChangePassword();
  const { control, formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { current_password: "", password: "" },
  });
  const [currentPassword, password] = useWatch({ control, name: ["current_password", "password"] });

  const submit = handleSubmit(async (values) => {
    try {
      await mutateAsync(values);
      toast.success("Senha alterada. As outras sessões foram encerradas.");
      onClose();
    } catch (failure) {
      const refused = refusedField(failure);
      if (refused?.field === "current_password" || refused?.field === "password") {
        setError(refused.field, { message: refused.message }, { shouldFocus: !isUnderDialog() });
      }
    }
  });

  return (
    <InlineForm
      alert={error && !refusedField(error) && failureText(error)}
      pending={isPending}
      submitLabel="Alterar senha"
      pendingLabel="Alterando…"
      onSubmit={submit}
      onCancel={onClose}
    >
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
