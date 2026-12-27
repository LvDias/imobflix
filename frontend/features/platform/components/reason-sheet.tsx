import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { Textarea } from "@/components/ui/textarea";
import { api } from "@/lib/api/client";
import { reasonSchema } from "../schemas/decision";
import { useArea, type ReasonKind } from "./area-context";
import { reasonOptions } from "./check-texts";
import type { SheetProps } from "./decision";
import { useDecision } from "./use-decision";

const texts = {
  refusal: {
    title: "Recusar",
    description: "Se o motivo não for a foto da carteira, o que depende da conferência, como o site, também sai do ar.",
    submit: "Recusar pedido",
    pending: "Recusando…",
    done: "Pedido recusado.",
  },
  suspension: {
    title: "Suspender",
    description: "O que depende dela, como o site, sai do ar agora. O corretor continua usando o sistema.",
    submit: "Suspender conferência",
    pending: "Suspendendo…",
    done: "Conferência suspensa.",
  },
};

type Props = SheetProps & { kind: ReasonKind };

export function ReasonSheet({ children, ...props }: Props & { children: React.ReactElement }) {
  const { title, submit, description } = texts[props.kind];
  return (
    <FormSheet
      trigger={children}
      title={title}
      noticeName={submit}
      description={description}
      open={props.open}
      onOpenChange={props.onOpenChange}
    >
      <ReasonForm {...props} />
    </FormSheet>
  );
}

function ReasonForm({ kind, check, ...answers }: Props) {
  const { draft, setDraft } = useArea();
  const { submit: submitLabel, pending, done } = texts[kind];
  const { failure, isStopped, send } = useDecision(done, answers);
  const userId = check.user_id;
  const written = draft?.userId === userId && draft.kind === kind ? draft : undefined;
  const form = useForm({
    resolver: zodResolver(reasonSchema),
    defaultValues: { reason: written?.reason ?? "", message: written?.message ?? "" },
  });
  const { control, formState, register, subscribe } = form;
  const [reason, message] = useWatch({ control, name: ["reason", "message"] });

  useEffect(
    () =>
      subscribe({
        formState: { values: true },
        callback: ({ values }) => setDraft({ ...values, userId, kind, reopens: true }),
      }),
    [subscribe, setDraft, userId, kind],
  );

  const submit = form.handleSubmit((values) => {
    const params = { path: { user_id: userId } };
    const body = { reason: values.reason, ...(values.reason === "other" && { message: values.message }) };
    return send(form, () =>
      kind === "refusal"
        ? api.POST("/api/platform/creci-checks/{user_id}/refusal", { params, body: { ...body, version: check.version } })
        : api.POST("/api/platform/creci-checks/{user_id}/suspension", { params, body }),
    );
  });

  return (
    <form noValidate method="post" onSubmit={submit} className="space-y-6">
      {failure}
      <Controller
        control={control}
        name="reason"
        render={({ field: { onChange, ...field }, fieldState }) => (
          <RadioField
            {...field}
            legend="Motivo"
            options={reasonOptions[kind]}
            onValueChange={onChange}
            error={fieldState.error?.message}
            className="gap-0"
          />
        )}
      />
      {reason === "other" && (
        <FormField
          label="Explique para o corretor"
          help="O corretor vai ler exatamente este texto. Não escreva dados de outras pessoas."
          error={formState.errors.message?.message}
        >
          {(field) => <Textarea {...field} {...register("message")} autoComplete="off" />}
        </FormField>
      )}
      <p className="text-sm">{check.full_name} recebe um e-mail e lê o motivo no perfil.</p>
      <FormSheetFooter
        destructive={kind === "suspension"}
        dirty={Boolean(reason || message)}
        pending={formState.isSubmitting}
        pendingLabel={pending}
        disabled={isStopped}
      >
        {submitLabel}
      </FormSheetFooter>
    </form>
  );
}
