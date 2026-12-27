import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm } from "react-hook-form";
import { formatDay } from "@/components/shared/business-date";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { FormSheet, FormSheetFooter } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { api } from "@/lib/api/client";
import { approvalSchema } from "../schemas/decision";
import { sourceTexts } from "./check-texts";
import type { SheetProps } from "./decision";
import { useDecision } from "./use-decision";

const sources = Object.entries(sourceTexts).map(([value, label]) => ({ value, label }));
const confirmations = [
  { name: "confirms_registration", label: "O número, o estado e o tipo são os mesmos." },
  { name: "confirms_name", label: "O nome é o mesmo do perfil." },
  { name: "confirms_active", label: "O conselho mostra a inscrição como ativa." },
  { name: "confirms_card", label: "A foto e o nome da carteira são da pessoa do perfil." },
] as const;

export function ApprovalSheet({
  hasSeenCard,
  children,
  ...props
}: SheetProps & { hasSeenCard: boolean; children: React.ReactElement }) {
  const { check, open, onOpenChange } = props;
  return (
    <FormSheet
      trigger={children}
      title="Aprovar"
      noticeName="Aprovar conferência"
      open={open}
      onOpenChange={onOpenChange}
      readOnly={!hasSeenCard}
    >
      {hasSeenCard ? <ApprovalForm key={check.version} {...props} /> : <p>Abra a foto da carteira antes de aprovar.</p>}
    </FormSheet>
  );
}

function ApprovalForm({ check, onSaved, onReload }: SheetProps) {
  const hasCard = check.state === "waiting";
  const { failure, isStopped, send } = useDecision("Conferência aprovada.", { onSaved, onReload });
  const form = useForm({
    resolver: zodResolver(approvalSchema),
    defaultValues: {
      source: "",
      confirms_registration: false,
      confirms_name: false,
      confirms_active: false,
      // Checking again looks only at the council.
      confirms_card: !hasCard,
    },
  });
  const { control, formState } = form;

  const submit = form.handleSubmit(({ confirms_card, ...confirmed }) =>
    send(form, () =>
      api.POST("/api/platform/creci-checks/{user_id}/approval", {
        params: { path: { user_id: check.user_id } },
        body: {
          ...confirmed,
          ...(hasCard && { confirms_card }),
          version: check.version,
          // The sign that was on the screen: another one now is refused.
          same_number: check.same_number,
        },
      }),
    ),
  );

  return (
    <form noValidate method="post" onSubmit={submit} className="space-y-6">
      {failure}
      {check.same_number && (
        <p className="text-sm font-semibold">Atenção: outra pessoa já foi conferida com este número.</p>
      )}
      <Controller
        control={control}
        name="source"
        render={({ field: { onChange, ...field }, fieldState }) => (
          <RadioField
            {...field}
            legend="Onde você conferiu?"
            options={sources}
            onValueChange={onChange}
            error={fieldState.error?.message}
            className="gap-0"
          />
        )}
      />
      <fieldset className="space-y-2">
        <legend className="mb-1 text-sm font-semibold">Confirme o que você viu</legend>
        {confirmations
          .filter(({ name }) => hasCard || name !== "confirms_card")
          .map(({ name, label }) => (
            <Controller
              key={name}
              control={control}
              name={name}
              render={({ field: { value, onChange, ...field }, fieldState }) => (
                <CheckboxRow
                  {...field}
                  label={label}
                  checked={value}
                  onCheckedChange={(checked) => onChange(checked === true)}
                  error={fieldState.error?.message}
                />
              )}
            />
          ))}
      </fieldset>
      <p className="text-sm">Vamos conferir de novo em {formatDay(check.next_check_on)}.</p>
      <FormSheetFooter dirty={formState.isDirty} pending={formState.isSubmitting} pendingLabel="Aprovando…" disabled={isStopped}>
        Aprovar conferência
      </FormSheetFooter>
    </form>
  );
}
