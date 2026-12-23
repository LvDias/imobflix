"use client";

import { useController, type Control, type FieldPath, type FieldValues } from "react-hook-form";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { RadioField } from "@/components/shared/radio-field";
import { isInAgency, useCurrentUser } from "@/lib/session";
import { useCanManagePrivacy } from "./identity-fields";

export function useOwnershipStart() {
  const { data: user } = useCurrentUser();
  return user && isInAgency(user) ? ("" as const) : null;
}

export function OwnershipField<Values extends FieldValues, Output>({
  control,
}: {
  control: Control<Values, unknown, Output>;
}) {
  const canManage = useCanManagePrivacy();
  const { field, fieldState } = useController({ control, name: "ownership" as FieldPath<Values> });
  const { onChange, value, ...rest } = field;
  if (value === null) {
    // The account is individual and has no field to show a refusal on.
    if (!fieldState.error) return null;
    return (
      <div ref={focusOnMount} tabIndex={-1}>
        <FormAlert>{fieldState.error.message}</FormAlert>
      </div>
    );
  }
  return (
    <RadioField
      {...rest}
      value={value}
      legend="Quem trouxe este cliente?"
      help="Para mudar depois, a outra parte precisa aceitar."
      options={[
        { value: "me", label: "Eu trouxe" },
        { value: "agency", label: canManage ? "A imobiliária" : "A imobiliária entregou" },
      ]}
      onValueChange={onChange}
      error={fieldState.error?.message}
      className="gap-0"
    />
  );
}
