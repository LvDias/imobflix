"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useEffect, useEffectEvent, useId, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { isTermsOutdated } from "@/components/shared/failure-text";
import { passwordAgain, requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { shownElement } from "@/components/shared/shown-element";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Textarea } from "@/components/ui/textarea";
import { useErasureWrites, type ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { formatDay } from "@/features/customers/shared/components/dates";
import { erasedItem, erasureHeadingId, isRented, whileRented } from "@/features/customers/shared/components/erasure-status";
import { FileField } from "@/features/customers/shared/components/file-field";
import { useSheet, type SheetControl } from "@/features/customers/shared/components/use-sheet";
import { text } from "@/features/customers/shared/schemas/text";
import { ApiError } from "@/lib/api/client";
import { AnswerClosingForm } from "./answer-closing-form";
import { ConfirmItemsForm } from "./confirm-items-form";
import { type ActOnErasure, type ErasureAction } from "./erasure-request";

const heading = () => document.querySelector("h1");
const headingRef = {
  get current() {
    return heading();
  },
};
const documentArrived = (error: unknown) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code === "conflict";

// The sheet belongs to the page, not to the row: the request may leave the list while the person writes.
export function useErasureSheet() {
  const { sheet, show, landOn } = useSheet(headingRef);
  const [acting, setActing] = useState<{ action: ErasureAction; request: ErasureRequest }>();
  const open: ActOnErasure = (action, request, opener) => {
    setActing({ action, request });
    show(opener);
  };
  return {
    acting,
    sheet,
    show: open,
    onDone(id: string) {
      landOn(() => shownElement(`#${erasureHeadingId(id)}`));
      sheet.onOpenChange(false);
    },
  };
}

export function ErasureSheet({
  acting,
  sheet,
  onDone,
  rows,
}: {
  acting: { action: ErasureAction; request: ErasureRequest } | undefined;
  sheet: SheetControl["sheet"];
  onDone: (id: string) => void;
  rows: ErasureRequest[];
}) {
  if (!acting) return null;
  const { action, request } = acting;
  const current = rows.find(({ id }) => id === request.id);
  const isOver = current?.status !== "open";
  const { title, Form } = forms[action];
  return (
    <FormSheet title={title} startsAtTitle {...sheet}>
      {isOver && action !== "answer" && <FormAlert>Este pedido não está mais aberto.</FormAlert>}
      <Form key={request.id} request={current ?? request} isOver={isOver} onDone={onDone} />
    </FormSheet>
  );
}

type FormProps = { request: ErasureRequest; isOver: boolean; onDone: (id: string) => void };

const forms: Record<ErasureAction, { title: string; Form: React.ComponentType<FormProps> }> = {
  contest: { title: "Contestar o pedido", Form: ContestForm },
  attach: { title: "Anexar pedido escrito", Form: AttachForm },
  answer: { title: "Responder sobre o negócio fechado", Form: AnswerForm },
  confirm: { title: "Conferir o que será apagado", Form: ConfirmForm },
};

function AnswerForm({ onDone, ...props }: FormProps) {
  return <AnswerClosingForm {...props} {...useFinish(onDone)} />;
}

function ConfirmForm({ onDone, ...props }: FormProps) {
  return <ConfirmItemsForm {...props} {...useFinish(onDone)} />;
}

// A save that ends after the sheet was discarded must not close the one that was opened later.
function useFinish(onDone: FormProps["onDone"]) {
  const formId = useId();
  return {
    formId,
    finish(id: string, notice: string) {
      toast.success(notice);
      if (document.getElementById(formId)) onDone(id);
    },
  };
}

const contestSchema = z.object({ reason: text(500).refine((reason) => reason !== "", "Diga por que você contesta.") });

const contestUnconfirmed =
  "Não deu para confirmar se a contestação foi enviada. Confira no pedido antes de tentar de novo.";
const attachUnconfirmed =
  "Não deu para confirmar se o pedido escrito foi anexado. Confira no pedido antes de tentar de novo.";

function ContestForm({ request, onDone }: FormProps) {
  const { contest, readBefore } = useErasureWrites();
  const { formId, finish } = useFinish(onDone);
  const saidLate = useLateFailure(contestUnconfirmed);
  const afterRedraw = useAfterRedraw();
  const [checking, setChecking] = useState(true);
  const [refusedAsAttached, setRefusedAsAttached] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ resolver: zodResolver(contestSchema), defaultValues: { reason: "" } });
  const { errors, isDirty, isSubmitting } = form.formState;
  const effectId = `${formId}-effect`;
  const isAttached = refusedAsAttached || Boolean(request.attached_at);

  // The document may have come after the page was read.
  const check = useEffectEvent(() => readBefore().finally(() => setChecking(false)));
  useEffect(() => void check(), []);

  const submit = form.handleSubmit(async ({ reason }) => {
    if (checking) return;
    setFailure(undefined);
    try {
      await contest(request.id, { reason, is_attached: isAttached });
    } catch (error) {
      if (saidLate(error)) return;
      if (documentArrived(error)) {
        setRefusedAsAttached(true);
        afterRedraw(() => document.getElementById(effectId)?.focus());
      } else if (!showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    finish(request.id, "Contestação enviada.");
  });

  return (
    <form id={formId} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} unconfirmed={contestUnconfirmed} />}
      <div className="space-y-4 text-sm">
        <p className="wrap-anywhere">
          Pedido: apagar {erasedItem(request)}
          {request.contact_name &&
            `${request.block || request.document_id ? " de" : ","} ${request.contact_name}`}
          .
        </p>
        <p>Não dá para retirar nem mudar a contestação.</p>
        <div id={effectId} role="status" tabIndex={-1}>
          {isAttached ? (
            <Alert role="presentation">
              <TriangleAlert className="text-warning!" aria-hidden />
              <AlertDescription className="text-foreground">
                <p>
                  <strong className="font-semibold">
                    O pedido escrito da pessoa já foi anexado. A sua contestação fica registrada, mas não impede que os
                    dados sejam apagados
                  </strong>{" "}
                  depois de {formatDay(request.contest_until)}.
                </p>
              </AlertDescription>
            </Alert>
          ) : (
            <p>
              Depois da contestação, a imobiliária tem um prazo para anexar o pedido escrito da pessoa.{" "}
              <strong className="font-semibold">Se anexar, os dados são apagados.</strong> Se não anexar, nada é
              apagado.
            </p>
          )}
          {isRented(request) && <p className="mt-2">{whileRented}</p>}
        </div>
      </div>
      <FormField
        label="Motivo da contestação"
        help="O titular e os administradores leem o motivo. Não escreva CPF, telefone ou renda do cliente. O motivo também sai na exportação dos dados do cliente."
        error={errors.reason?.message}
      >
        {(control) => <Textarea {...control} {...form.register("reason")} rows={4} readOnly={isSubmitting} />}
      </FormField>
      <FormSheetFooter
        dirty={isDirty}
        pending={isSubmitting || checking}
        isChecking={checking}
        pendingLabel={checking ? "Conferindo…" : "Enviando…"}
        describedBy={effectId}
      >
        Enviar contestação
      </FormSheetFooter>
    </form>
  );
}

function AttachForm({ request, onDone }: FormProps) {
  const { attach } = useErasureWrites();
  const { formId, finish } = useFinish(onDone);
  const saidLate = useLateFailure(attachUnconfirmed);
  const afterRedraw = useAfterRedraw();
  const [passwordAsked, setPasswordAsked] = useState(false);
  const [progress, setProgress] = useState(0);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ defaultValues: { file: null as File | null, current_password: "" } });
  const { errors, isDirty, isSubmitting } = form.formState;
  const password = useWatch({ control: form.control, name: "current_password" });
  // The term to contest is over: attaching erases soon after.
  const erasesNow = passwordAsked || request.attach_needs_password;

  const submit = form.handleSubmit(async ({ file, current_password }) => {
    if (!file) return;
    setFailure(undefined);
    setProgress(0);
    try {
      await attach(request.id, { file, password: erasesNow ? current_password : undefined }, setProgress);
    } catch (error) {
      if (saidLate(error)) return;
      form.setValue("current_password", "");
      if (erasesNow && isTermsOutdated(error)) form.setError("current_password", { message: passwordAgain });
      if (error instanceof ApiError && error.status === 422 && error.detail?.field === "current_password") {
        const { message } = error.detail;
        setPasswordAsked(true);
        afterRedraw(() => form.setError("current_password", { message }, { shouldFocus: true }));
      } else if (!showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    finish(request.id, "Pedido escrito anexado.");
  });

  return (
    <form id={formId} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} unconfirmed={attachUnconfirmed} />}
      <div className="space-y-4 text-sm">
        <p className="wrap-anywhere">
          Anexe o documento em que {request.contact_name ?? "a pessoa"} pede para apagar os dados.
        </p>
        <p id={`${formId}-effect`} role="status">
          {isRented(request) ? (
            whileRented
          ) : erasesNow ? (
            <strong className="font-semibold">
              Ao anexar, os dados são apagados em seguida. Não dá para desfazer.
            </strong>
          ) : (
            <>
              Nada é apagado antes de {formatDay(request.contest_until)}. Depois dessa data, os dados são apagados,
              mesmo com contestação. <strong className="font-semibold">Não dá para desfazer.</strong>
            </>
          )}
        </p>
      </div>
      <Controller
        control={form.control}
        name="file"
        rules={{ validate: (file) => file !== null || "Escolha o arquivo." }}
        render={({ field: { ref, value, onChange } }) => (
          <FileField
            ref={ref}
            label="Pedido escrito da pessoa"
            help="PDF, JPG, PNG ou WebP, até 20 MB. Quem trouxe o cliente sabe que você anexou, mas não abre o arquivo. Depois de enviado, não dá para trocar."
            error={errors.file?.message}
            file={value}
            onChange={onChange}
            disabled={isSubmitting}
          />
        )}
      />
      {erasesNow && (
        <FormField label="Senha atual" error={errors.current_password?.message}>
          {(control) => (
            <PasswordField
              {...control}
              {...form.register("current_password", { validate: (value) => value !== "" || requiredField })}
              value={password}
              autoComplete="current-password"
              readOnly={isSubmitting}
            />
          )}
        </FormField>
      )}
      <FormSheetFooter
        destructive={erasesNow}
        dirty={isDirty}
        pending={isSubmitting}
        pendingLabel={`Enviando… ${Math.floor(progress * 100)}%`}
        describedBy={`${formId}-effect`}
      >
        Anexar
      </FormSheetFooter>
    </form>
  );
}
