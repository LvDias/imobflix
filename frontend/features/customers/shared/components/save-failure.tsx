import type { FieldValues, Path, UseFormReturn } from "react-hook-form";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { ApiError } from "@/lib/api/client";

export function showFieldFailure<Values extends FieldValues>(
  form: Pick<UseFormReturn<Values>, "getValues" | "setError">,
  error: unknown,
  formNames: Record<string, string> = {},
) {
  if (!(error instanceof ApiError) || error.status !== 422) return false;
  const { field: apiField, message } = error.detail ?? {};
  const field = apiField && (formNames[apiField] ?? apiField);
  if (!field || !(field in form.getValues())) return false;
  form.setError(field as Path<Values>, { message }, { shouldFocus: true });
  return true;
}

export function SaveFailure({ error }: { error: Error }) {
  return (
    <div ref={focusOnMount} tabIndex={-1}>
      <FormAlert>{failureText(error)}</FormAlert>
    </div>
  );
}
