import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { PasswordField } from "@/components/shared/password-field";
import { currentPasswordSchema, refusedField, secondStepSchemas } from "./fields";
import { InlineForm } from "./inline-form";
import { SecondStepField, type CodeKind } from "./second-step-field";
import { isUnderDialog } from "./use-form-focus";

const revokeAfterMs = 40_000;
const passwordOnlySchema = z.object({ current_password: currentPasswordSchema, code: z.string() });

export function saveFile(file: Blob, name: string) {
  const url = URL.createObjectURL(file);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), revokeAfterMs);
}

type Props<T> = {
  label: string;
  submitLabel: string;
  pendingLabel: string;
  asksForCode: boolean;
  send: {
    mutateAsync: (identity: { current_password: string; code: string }) => Promise<T>;
    error: Error | null;
    isPending: boolean;
  };
  failure: (error: Error) => React.ReactNode;
  onDone: (answer: T) => void;
  onCancel: () => void;
  /** Read before the password, and the description of the form. */
  children: React.ReactNode;
};

// The password, and the code of who uses the two steps, before a file with everything.
export function IdentityForm<T>({ label, submitLabel, pendingLabel, asksForCode, send, failure, onDone, onCancel, children }: Props<T>) {
  const descriptionId = useId();
  const [kind, setKind] = useState<CodeKind>("app");
  const { mutateAsync, error, isPending } = send;
  const { clearErrors, control, formState, handleSubmit, register, setError, setValue } = useForm({
    resolver: zodResolver(asksForCode ? secondStepSchemas[kind] : passwordOnlySchema),
    defaultValues: { current_password: "", code: "" },
  });
  const password = useWatch({ control, name: "current_password" });

  const submit = handleSubmit(async (values) => {
    try {
      onDone(await mutateAsync(values));
    } catch (problem) {
      const refused = refusedField(problem);
      if (refused?.field === "current_password" || refused?.field === "code") {
        setError(refused.field, { message: refused.message }, { shouldFocus: !isUnderDialog() });
      }
    }
  });

  return (
    <InlineForm
      alert={error && !refusedField(error) && failure(error)}
      pending={isPending}
      submitLabel={submitLabel}
      pendingLabel={pendingLabel}
      label={label}
      describedBy={descriptionId}
      onSubmit={submit}
      onCancel={onCancel}
    >
      <div id={descriptionId}>{children}</div>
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
      {asksForCode && (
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
      )}
    </InlineForm>
  );
}
