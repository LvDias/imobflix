"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { CodeField } from "@/components/shared/code-field";
import { failureText } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { SupportContact } from "@/components/shared/support-contact";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { useDisableTwoFactor } from "../api/use-two-factor";
import { codeSchema, currentPasswordSchema } from "./fields";
import { InlineForm } from "./inline-form";

const schemas = {
  app: z.object({ current_password: currentPasswordSchema, code: codeSchema }),
  recovery: z.object({ current_password: currentPasswordSchema, code: z.string().trim().min(1, requiredField) }),
};

export function TwoFactorDisable({
  isOnNow,
  onOff,
  onCancel,
}: {
  isOnNow: () => Promise<boolean>;
  onOff: () => void;
  onCancel: () => void;
}) {
  const [kind, setKind] = useState<keyof typeof schemas>("app");
  const { mutateAsync, error } = useDisableTwoFactor();
  const { clearErrors, control, formState, handleSubmit, register, setValue } = useForm({
    resolver: zodResolver(schemas[kind]),
    defaultValues: { current_password: "", code: "" },
  });
  const password = useWatch({ control, name: "current_password" });

  const submit = handleSubmit(async (values) => {
    try {
      await mutateAsync(values);
      toast.success("Verificação em duas etapas desativada.");
      onOff();
    } catch (failure) {
      if (failure instanceof ApiError && failure.status === 409 && !(await isOnNow())) onOff();
    }
  });

  return (
    <InlineForm
      alert={error && failureText(error)}
      pending={formState.isSubmitting}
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
      <div className="space-y-2">
        {kind === "app" ? (
          <FormField
            key="app"
            label="Código do aplicativo"
            help="Cada código vale uma vez. Se acabou de usar um, espere o próximo."
            error={formState.errors.code?.message}
          >
            {(field) => <CodeField {...field} {...register("code")} autoComplete="off" />}
          </FormField>
        ) : (
          <FormField key="recovery" label="Código de recuperação" error={formState.errors.code?.message}>
            {(field) => (
              <Input
                {...field}
                {...register("code")}
                type="text"
                autoComplete="off"
                autoCapitalize="none"
                autoCorrect="off"
                spellCheck={false}
                className="font-mono md:h-11"
              />
            )}
          </FormField>
        )}
        <Button
          type="button"
          variant="link"
          className="h-11 px-0"
          onClick={() => {
            setValue("code", "");
            clearErrors("code");
            setKind(kind === "app" ? "recovery" : "app");
          }}
        >
          {kind === "app" ? "Usar um código de recuperação" : "Usar o código do aplicativo"}
        </Button>
        {kind === "recovery" && (
          <p className="text-sm text-muted-foreground">
            Perdeu o celular e os códigos? <SupportContact />
          </p>
        )}
      </div>
    </InlineForm>
  );
}
