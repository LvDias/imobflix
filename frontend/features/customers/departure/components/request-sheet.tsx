"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { showFieldFailure } from "@/components/shared/save-failure";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { Textarea } from "@/components/ui/textarea";
import { formatDay } from "@/features/customers/shared/components/dates";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { text } from "@/features/customers/shared/schemas/text";
import { ApiError } from "@/lib/api/client";
import { useMyDepartureWrites, type CustomerRequest } from "../api/use-record";
import { contestErasure } from "../api/use-requests-to-answer";
import { answerSent, arrivedBeforeTerms, isInAgency, isOneItem, unsureAnswer, whatIsErased, whoAsked } from "./request-texts";
import { UnsureFailure } from "./unsure-failure";

export type RequestAction = "erase" | "contest";
// `departureId` is absent in what the agency asks of who is still there: that is only contested, by another route.
// `isBeforeTerms`: the account of this person is closed until they accept the new terms.
type Props = { departureId?: string; isBeforeTerms?: boolean; request: CustomerRequest; waitForAnswer: (waits: boolean) => void; onDone: () => void };
// Whether any property left with this person, never whether this customer is in one.
type EraseProps = Props & { hasProperties: boolean };

// The page behind is read again: the request changed, or the answer was lost and may have been recorded.
const mayHaveChanged = (error: unknown) =>
  error instanceof Error && (isUnconfirmed(error) || (error instanceof ApiError && [404, 409].includes(error.status)));

export function RequestSheet({
  action,
  sheet,
  hasProperties,
  ...props
}: EraseProps & { action: RequestAction; sheet: SheetControl["sheet"] }) {
  const { request } = props;
  // Once it is answered the name is gone, and the title must not change under who is typing.
  const [who] = useState(() => whoAsked(request));
  const what = `${whatIsErased(request)} de ${who}`;
  const erase = request.has_arrived && isOneItem(request) ? `Você já apagou ${what}?` : `Apagar ${what}?`;
  return (
    <FormSheet title={action === "erase" ? erase : "Contestar o pedido"} startsAtTitle {...sheet}>
      {request.answer && <FormAlert>Este pedido não está mais aberto.</FormAlert>}
      {action === "erase" ? <EraseForm {...props} hasProperties={hasProperties} /> : <ContestForm {...props} what={what} />}
    </FormSheet>
  );
}

function eraseEffect(request: CustomerRequest) {
  if (request.has_arrived) return "Isto só registra a resposta: nada é apagado por aqui.";
  if (request.was_removed) return "A imobiliária apaga estes dados, menos os dados que ficam guardados por causa de um negócio fechado.";
  if (request.is_held) {
    return "A imobiliária também apaga estes dados, menos os dados que ficam guardados por causa de um negócio fechado, e eles não vão para a sua conta.";
  }
  if (isOneItem(request)) return "Este dado não vai chegar à sua conta. O resto do cliente continua esperando por você.";
  return "Os dados deste cliente não vão chegar à sua conta.";
}

function EraseForm({ departureId = "", isBeforeTerms, request, hasProperties, waitForAnswer, onDone }: EraseProps) {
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
  // The customer reached the account of this person with the sheet open: what the button does is another thing now.
  const [seenArrival, setSeenArrival] = useState(request.has_arrived);
  const [arrivedMeanwhile, setArrivedMeanwhile] = useState(false);
  if (request.has_arrived !== seenArrival) {
    setSeenArrival(request.has_arrived);
    setArrivedMeanwhile(request.has_arrived && !request.answer);
  }
  const isConflict = failure instanceof ApiError && failure.status === 409;
  useEffect(() => {
    if (arrivedMeanwhile) form.setValue("current_password", "");
  }, [arrivedMeanwhile, form]);

  const submit = form.handleSubmit(async ({ current_password }) => {
    setFailure(undefined);
    waitForAnswer(true);
    let answered: Awaited<ReturnType<typeof answerRequest>>;
    try {
      answered = await answerRequest(request.id, { answer: "done", current_password, saw_arrival: request.has_arrived });
    } catch (error) {
      if (mayHaveChanged(error)) void reload();
      else waitForAnswer(false);
      if (isLate(error)) return;
      form.setValue("current_password", "");
      if (!showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    const erasedNow = isInAgency(request) ? "Pedido para apagar enviado." : "Dados apagados.";
    toast.success(!erases ? "Resposta enviada." : ((answered && answerSent(answered)) ?? erasedNow));
    await reload();
    // An answer that is late must not close the sheet of another request.
    if (document.getElementById(id)) onDone();
  });

  const arrival = arrivedMeanwhile && (
    <div ref={focusOnMount} tabIndex={-1}>
      <FormAlert>
        Este cliente chegou à sua conta enquanto esta página estava aberta. Nada foi apagado.{" "}
        {isBeforeTerms
          ? arrivedBeforeTerms(request)
          : isOneItem(request)
            ? "Apague este dado no cadastro e depois marque aqui."
            : "Responda a ele e, se for o caso, use Anonimizar no cadastro."}
      </FormAlert>
    </div>
  );
  // Who arrived whole is erased only in the record itself.
  if (arrivedMeanwhile && !isOneItem(request)) {
    return (
      <div className="space-y-4">
        {arrival}
        <SheetClose asChild>
          <Button variant="outline" className="h-11 w-full md:h-9 md:w-auto">
            Fechar
          </Button>
        </SheetClose>
      </div>
    );
  }
  return (
    <form id={id} noValidate className="space-y-6" onSubmit={submit}>
      {arrival}
      {failure && !(arrivedMeanwhile && isConflict) && <UnsureFailure error={failure} unsure={unsureAnswer} />}
      <div id={`${id}-effect`} className="space-y-2 text-sm">
        <p>
          {eraseEffect(request)} <strong className="font-semibold">Não dá para desfazer.</strong>
        </p>
        {hasProperties && !isOneItem(request) && (
          <>
            <p>
              Se esta pessoa é a única proprietária de um imóvel que ainda não chegou à sua conta, o imóvel, as fotos
              e os arquivos também são apagados. Se o imóvel tem outro dono, ele continua. São apagados só os dados desta
              pessoa, a autorização que só ela deu e os arquivos das locações em que ela está.
            </p>
            {/* Always, like the one above: no property of this customer may be told apart here. */}
            <p>
              Se houver locação em um destes imóveis, os dados podem ficar guardados por até 5 anos depois que ela
              acabar, e o imóvel espera até lá, mesmo que tenha outro dono.
            </p>
          </>
        )}
      </div>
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
  const { answerRequest, reload } = useMyDepartureWrites(departureId ?? "");
  const isBroker = departureId === undefined;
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
      if (isBroker) await contestErasure(request.id, { reason, is_attached: isAttached });
      else await answerRequest(request.id, { answer: "contested", reason, saw_document: isAttached });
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
        <div id={effectId} role="status" tabIndex={-1} className="space-y-4">
          {/* A yes of the agency erases only its own copy of who left. */}
          {request.has_own_erasure_request && agencyReads && (
            <p>
              <strong className="font-semibold">
                Você registrou que este cliente pediu para ser apagado. Se a imobiliária concordar com aquele pedido, os
                dados dele são apagados mesmo com esta contestação.
              </strong>
            </p>
          )}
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
              {isBroker && " Se não anexar, nada é apagado."}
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
            ? `O titular e os administradores leem o motivo. Não escreva CPF, telefone ou renda do cliente.${isBroker ? " O motivo também sai na exportação dos dados do cliente." : ""}`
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
