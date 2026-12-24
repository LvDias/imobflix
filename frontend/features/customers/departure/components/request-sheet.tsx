"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useId, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { showFieldFailure } from "@/components/shared/save-failure";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Textarea } from "@/components/ui/textarea";
import { formatDay } from "@/features/customers/shared/components/dates";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { text } from "@/features/customers/shared/schemas/text";
import { ApiError } from "@/lib/api/client";
import { useMyDepartureWrites, type CustomerRequest } from "../api/use-record";
import { isInAgency, isOneItem, unsureAnswer, whatIsErased, whoAsked } from "./request-texts";
import { UnsureFailure } from "./unsure-failure";

export type RequestAction = "erase" | "contest";
type Props = { departureId: string; request: CustomerRequest; waitForAnswer: (waits: boolean) => void; onDone: () => void };

// The page behind is read again: the request changed, or the answer was lost and may have been recorded.
const mayHaveChanged = (error: unknown) =>
  error instanceof Error && (isUnconfirmed(error) || (error instanceof ApiError && [404, 409].includes(error.status)));

export function RequestSheet({ action, sheet, ...props }: Props & { action: RequestAction; sheet: SheetControl["sheet"] }) {
  const { request } = props;
  // Once it is answered the name is gone, and the title must not change under who is typing.
  const [who] = useState(() => whoAsked(request));
  const what = `${whatIsErased(request)} de ${who}`;
  const erase = request.has_arrived ? `Você já apagou ${what}?` : `Apagar ${what}?`;
  return (
    <FormSheet title={action === "erase" ? erase : "Contestar o pedido"} startsAtTitle {...sheet}>
      {request.answer && <FormAlert>Este pedido não está mais aberto.</FormAlert>}
      {action === "erase" ? <EraseForm {...props} /> : <ContestForm {...props} what={what} />}
    </FormSheet>
  );
}

function eraseEffect(request: CustomerRequest) {
  if (request.has_arrived) return "Isto só registra a resposta: nada é apagado por aqui.";
  if (request.was_removed) return "A imobiliária apaga estes dados, menos o que um negócio fechado exige.";
  if (request.is_held) {
    return "A imobiliária também apaga estes dados, menos o que um negócio fechado exige, e eles não vão para a sua conta.";
  }
  if (isOneItem(request)) return "Este dado não vai chegar à sua conta. O resto do cliente continua esperando por você.";
  return "Eles não vão chegar à sua conta.";
}

function EraseForm({ departureId, request, waitForAnswer, onDone }: Props) {
  const { answerRequest, reload } = useMyDepartureWrites(departureId);
  const id = useId();
  const isLate = useLateFailure(unsureAnswer);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({
    resolver: zodResolver(z.object({ current_password: z.string().min(1, requiredField) })),
    defaultValues: { current_password: "" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;
  const password = useWatch({ control: form.control, name: "current_password" });
  const erases = !request.has_arrived;

  const submit = form.handleSubmit(async ({ current_password }) => {
    setFailure(undefined);
    waitForAnswer(true);
    try {
      await answerRequest(request.id, { answer: "done", current_password });
    } catch (error) {
      if (mayHaveChanged(error)) void reload();
      else waitForAnswer(false);
      if (isLate(error)) return;
      form.setValue("current_password", "");
      if (!showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    toast.success(!erases ? "Resposta enviada." : isInAgency(request) ? "Pedido para apagar enviado." : "Dados apagados.");
    await reload();
    // An answer that is late must not close the sheet of another request.
    if (document.getElementById(id)) onDone();
  });

  return (
    <form id={id} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <UnsureFailure error={failure} unsure={unsureAnswer} />}
      <p id={`${id}-effect`} className="text-sm">
        {eraseEffect(request)} <strong className="font-semibold">Não dá para desfazer.</strong>
      </p>
      <FormField label="Senha atual" error={errors.current_password?.message}>
        {(control) => (
          <PasswordField
            {...control}
            {...form.register("current_password")}
            value={password}
            autoComplete="current-password"
            readOnly={isSubmitting}
          />
        )}
      </FormField>
      <FormSheetFooter
        destructive={erases}
        dirty={isDirty}
        pending={isSubmitting}
        pendingLabel={erases ? "Apagando…" : "Enviando…"}
        describedBy={`${id}-effect`}
      >
        {erases ? "Apagar dados" : "Já apaguei"}
      </FormSheetFooter>
    </form>
  );
}

const contestSchema = z.object({ reason: text(500).refine((reason) => reason !== "", "Diga por que você contesta.") });

function ContestForm({ departureId, request, waitForAnswer, onDone, what }: Props & { what: string }) {
  const { answerRequest, reload } = useMyDepartureWrites(departureId);
  const id = useId();
  const isLate = useLateFailure(unsureAnswer);
  const afterRedraw = useAfterRedraw();
  const [refusedAsAttached, setRefusedAsAttached] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ resolver: zodResolver(contestSchema), defaultValues: { reason: "" } });
  const { errors, isDirty, isSubmitting } = form.formState;
  const isAttached = refusedAsAttached || request.is_attached;
  const agencyReads = isInAgency(request);
  const effectId = `${id}-effect`;

  const submit = form.handleSubmit(async ({ reason }) => {
    setFailure(undefined);
    waitForAnswer(true);
    try {
      await answerRequest(request.id, { answer: "contested", reason, saw_document: isAttached });
    } catch (error) {
      if (mayHaveChanged(error)) void reload();
      else waitForAnswer(false);
      if (isLate(error)) return;
      // The written request came after the page was read: the warning is read before a new click.
      if (error instanceof ApiError && error.status === 409 && error.detail?.code === "conflict") {
        setRefusedAsAttached(true);
        afterRedraw(() => document.getElementById(effectId)?.focus());
      } else if (!showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    toast.success("Contestação enviada.");
    await reload();
    if (document.getElementById(id)) onDone();
  });

  return (
    <form id={id} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <UnsureFailure error={failure} unsure={unsureAnswer} />}
      <div className="space-y-4 text-sm">
        <p className="wrap-anywhere">Pedido: apagar {what}.</p>
        <p>Não dá para retirar nem mudar a contestação.</p>
        <div id={effectId} role="status" tabIndex={-1}>
          {agencyReads && isAttached ? (
            <Alert role="presentation">
              <TriangleAlert className="text-warning!" aria-hidden />
              <AlertDescription className="text-foreground">
                <p>
                  <strong className="font-semibold">
                    O pedido escrito da pessoa já foi anexado. A sua contestação fica registrada, mas não impede que os
                    dados sejam apagados
                  </strong>
                  {request.answer_until && ` depois de ${formatDay(request.answer_until)}`}.
                </p>
              </AlertDescription>
            </Alert>
          ) : agencyReads ? (
            <p>
              Depois da contestação, a imobiliária tem um prazo para anexar o pedido escrito da pessoa.{" "}
              <strong className="font-semibold">Se anexar, os dados são apagados.</strong>
            </p>
          ) : (
            <p>
              Os dados continuam {request.has_arrived ? "na sua conta" : "esperando por você"}. A imobiliária não fica
              sabendo.
            </p>
          )}
        </div>
      </div>
      <FormField
        label="Motivo da contestação"
        help={
          agencyReads
            ? "O titular e os administradores leem o motivo. Não escreva CPF, telefone ou renda do cliente."
            : "Só você lê o motivo. Não escreva CPF, telefone ou renda do cliente."
        }
        error={errors.reason?.message}
      >
        {(control) => <Textarea {...control} {...form.register("reason")} rows={4} readOnly={isSubmitting} />}
      </FormField>
      <FormSheetFooter dirty={isDirty} pending={isSubmitting} pendingLabel="Enviando…" describedBy={effectId}>
        Enviar contestação
      </FormSheetFooter>
    </form>
  );
}
