import { ExternalLink, TriangleAlert } from "lucide-react";
import { useEffect, useEffectEvent, useId, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { focusOnMount, isTermsOutdated } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { passwordAgain, requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { useErasureWrites, type ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { useMemberName } from "@/features/customers/shared/api/use-ownership";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { erasedItem, isRented, whileRented } from "@/features/customers/shared/components/erasure-status";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { MemberName } from "@/features/customers/shared/components/member-name";
import { ApiError } from "@/lib/api/client";

type Closing = ErasureRequest["closings"][number];

const unconfirmed = "Não deu para confirmar se a resposta foi registrada. Confira no pedido antes de tentar de novo.";
const noTitle = "Negócio sem título do imóvel";
const earlierDeal = "um negócio que foi fechado antes do pedido";
const day = (instant: string) => formatDay(localDateTime(instant).date);
const idsOf = (closings: Closing[]) => closings.map(({ closing_id }) => closing_id).sort();

function DealTabLink({ closing: { deal_id, property_title } }: { closing: Closing }) {
  return (
    <a
      href={`/negocios/${deal_id}`}
      target="_blank"
      rel="noopener"
      className="inline-flex min-h-11 items-center gap-1 font-semibold text-primary underline wrap-anywhere md:min-h-0"
    >
      {property_title ?? noTitle} <span className="sr-only">(abre em nova aba)</span>
      <ExternalLink className="size-3.5 shrink-0" aria-hidden />
    </a>
  );
}

function Finished({ children, close }: { children: React.ReactNode; close: string }) {
  return (
    <div className="space-y-4 text-sm">
      {children}
      <SheetClose asChild>
        <Button variant="outline" className="h-11 w-full md:h-9 md:w-auto">
          {close}
        </Button>
      </SheetClose>
    </div>
  );
}

export function AnswerClosingForm({
  request: live,
  isOver,
  formId,
  finish,
}: {
  request: ErasureRequest;
  // The request ended, or left the list, with the sheet open.
  isOver: boolean;
  formId: string;
  finish: (id: string, notice: string) => void;
}) {
  const { readBefore } = useErasureWrites();
  const afterRedraw = useAfterRedraw();
  const [toYes] = useState(Boolean(live.refused_at));
  const [checking, setChecking] = useState(true);
  // What was on screen when it was sent: the answer changes the request before the sheet closes.
  const [sent, setSent] = useState<ErasureRequest>();
  const [refusal, setRefusal] = useState<Error>();
  const [judged, setJudged] = useState<string[]>();
  const [conflict, setConflict] = useState(false);
  const check = useEffectEvent(() => readBefore().finally(() => setChecking(false)));
  useEffect(() => void check(), []);

  const request = sent ?? live;
  const asked = request.closings.filter(({ is_confirmed }) => !is_confirmed);
  const ids = idsOf(asked);
  const hasChanged = conflict || (judged !== undefined && judged.join() !== ids.join());
  const nothingLeft = !request.can_answer_closing || asked.length === 0 || Boolean(request.refused_at) !== toYes;

  function content() {
    if (refusal) {
      const isForbidden = refusal instanceof ApiError && refusal.status === 403;
      return (
        <Finished close="Fechar">
          {isForbidden ? (
            <div ref={focusOnMount} data-slot="save-failure" tabIndex={-1}>
              <FormAlert>Você não pode mais responder a este pedido.</FormAlert>
            </div>
          ) : (
            <SaveFailure error={refusal} />
          )}
        </Finished>
      );
    }
    if (!sent && checking) return <LoadingRows rows={6} />;
    if (!sent && (isOver || nothingLeft)) {
      return (
        <Finished close="Entendi">
          <p ref={focusOnMount} tabIndex={-1}>
            {isOver
              ? "Este pedido não está mais aberto."
              : "Não há mais nada para responder. O negócio foi reaberto ou outra pessoa já respondeu."}
          </p>
        </Finished>
      );
    }
    return (
      <>
        {hasChanged && (
          <div key={`alert ${ids.join()}`} ref={focusOnMount} data-slot="save-failure" tabIndex={-1}>
            <FormAlert>
              <p>
                <strong className="font-semibold">Os negócios deste pedido mudaram.</strong> Nada foi respondido. Confira
                a lista e responda de novo.
              </p>
            </FormAlert>
          </div>
        )}
        <Answer
          // A choice was given for one list, never for another.
          key={ids.join()}
          request={request}
          asked={asked}
          isNew={(id) => hasChanged && judged !== undefined && !judged.includes(id)}
          toYes={toYes}
          // The alert and "Novo" stay until the next answer is sent, so that nothing moves under the finger.
          onChoose={() => {
            if (!hasChanged) setJudged(ids);
          }}
          onJudge={() => {
            setJudged(ids);
            setConflict(false);
          }}
          onSend={() => setSent(request)}
          onRefused={setRefusal}
          onConflict={() => setConflict(true)}
          onFailed={(show) => {
            setSent(undefined);
            afterRedraw(show);
          }}
          onDone={(notice) => finish(request.id, notice)}
        />
      </>
    );
  }
  return (
    <div id={formId} className="space-y-6">
      {content()}
    </div>
  );
}

function Answer({
  request,
  asked,
  isNew,
  toYes,
  onChoose,
  onJudge,
  onSend,
  onRefused,
  onConflict,
  onFailed,
  onDone,
}: {
  request: ErasureRequest;
  asked: Closing[];
  isNew: (closingId: string) => boolean;
  toYes: boolean;
  onChoose: () => void;
  onJudge: () => void;
  onSend: () => void;
  onRefused: (error: Error) => void;
  onConflict: () => void;
  onFailed: (show: () => void) => void;
  onDone: (notice: string) => void;
}) {
  const id = useId();
  const { answerClosing } = useErasureWrites();
  const saidLate = useLateFailure(unconfirmed);
  const memberName = useMemberName();
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ defaultValues: { answer: toYes ? "yes" : "", current_password: "" } });
  const { errors, isDirty, isSubmitting } = form.formState;
  const [answer, password] = useWatch({ control: form.control, name: ["answer", "current_password"] });

  const confirmed = request.closings.filter(({ is_confirmed }) => is_confirmed);
  // The API says until when the data stays even after a no, never because of which deal.
  const keptUntil = request.kept_anyway_until;
  const holder = confirmed.find(({ keeps_until }) => keeps_until === keptUntil);
  const latest = asked.map(({ keeps_until }) => keeps_until).sort().at(-1) ?? "";
  const isContested = Boolean(request.contested_at) && !request.attached_at;
  // The term to contest is over, and nothing else stops the erasure. A copy left by who went with the broker has no term.
  const erasesNow =
    !keptUntil &&
    !isRented(request) && (request.is_only_agency_copy || (!isContested && request.attach_needs_password));
  const erasure = `${request.is_only_agency_copy ? "A cópia que ficou na imobiliária é apagada" : "Os dados são apagados"} em seguida. Não dá para desfazer.`;
  const many = asked.length > 1;
  const yesHelp = "O pedido espera até essa data. Depois do Sim, só reabrir o negócio volta atrás.";

  function effectOfNo() {
    if (isRented(request)) return whileRented;
    if (keptUntil) {
      const rest = confirmed.length > 1 ? ` e de mais ${confirmed.length - 1}` : "";
      const cause = holder
        ? `do negócio já confirmado: ${holder.property_title ?? noTitle}${rest}`
        : `de ${request.kept_by === "ended_rental" ? "uma locação encerrada" : earlierDeal}`;
      return `Mesmo com o Não, os dados continuam guardados até ${formatDay(keptUntil)}, por causa ${cause}.`;
    }
    if (erasesNow) return erasure;
    if (isContested) {
      const until = request.attach_until ? ` até ${formatDay(request.attach_until)}` : "";
      return `${memberName(request.broker_id) ?? "Quem trouxe o cliente"} contestou. Sem o pedido escrito da pessoa${until}, o pedido termina e nada é apagado.`;
    }
    return `Nada é apagado antes de ${formatDay(request.contest_until)}. Depois dessa data, o pedido segue.`;
  }

  const submit = form.handleSubmit(async ({ answer, current_password }) => {
    const keepsData = answer === "yes";
    setFailure(undefined);
    onJudge();
    onSend();
    try {
      await answerClosing(request.id, {
        keeps_data: keepsData,
        closing_ids: asked.map(({ closing_id }) => closing_id),
        ...(!keepsData && { current_password }),
      });
    } catch (error) {
      if (saidLate(error) || !(error instanceof Error)) return;
      const { status, detail } = error instanceof ApiError ? error : {};
      const newTerms = isTermsOutdated(error);
      if ((status === 403 && !newTerms) || (status === 409 && detail?.code === "refused")) return onRefused(error);
      if (status === 409) {
        form.reset();
        onFailed(() => {});
        return onConflict();
      }
      form.setValue("current_password", "");
      return onFailed(() => {
        if (newTerms && !keepsData) form.setError("current_password", { message: passwordAgain });
        if (!showFieldFailure(form, error)) setFailure(error);
      });
    }
    onDone(keepsData ? "Resposta registrada. Os dados ficam guardados." : "Resposta registrada.");
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} unconfirmed={unconfirmed} />}
      <div className="space-y-4 text-sm wrap-anywhere">
        <p>
          Pedido para apagar {erasedItem(request)}
          {request.contact_name && `${request.block || request.document_id ? " de" : ","} ${request.contact_name}`}, feito
          em {day(request.created_at)}.
        </p>
        <h3 className="text-base font-semibold">Fechado depois do pedido</h3>
        <ul className="divide-y rounded-md border px-3">
          {asked.map((closing) => (
            <li key={closing.closing_id} className="space-y-1 py-3">
              <p className="flex flex-wrap items-center gap-x-2">
                <DealTabLink closing={closing} />
                {isNew(closing.closing_id) && <Badge>Novo</Badge>}
              </p>
              <p>Data do fechamento: {formatDay(closing.closed_on)}</p>
              <p className="text-muted-foreground">
                Registrado aqui por <MemberName id={closing.closed_by_id} /> em {day(closing.recorded_at)}{" "}
                {localDateTime(closing.recorded_at).time}
              </p>
              {closing.closed_on < localDateTime(request.created_at).date && (
                <p>A data digitada é anterior ao pedido, mas o registro foi feito depois.</p>
              )}
            </li>
          ))}
        </ul>
        {(confirmed.length > 0 || keptUntil) && (
          <>
            <h3 className="text-base font-semibold">Já guardam os dados</h3>
            <ul className="divide-y rounded-md border px-3">
              {confirmed.map((closing) => (
                <li key={closing.closing_id} className="py-3">
                  <DealTabLink closing={closing} />
                  <p>até {formatDay(closing.keeps_until)}</p>
                </li>
              ))}
              {keptUntil && !holder && (
                <li className="py-3">
                  <p className="font-semibold first-letter:uppercase">{earlierDeal}</p>
                  <p>até {formatDay(keptUntil)}</p>
                </li>
              )}
            </ul>
          </>
        )}
      </div>
      {toYes ? (
        <p id={`${id}-effect`} className="text-sm">
          Os dados ficam guardados até {formatDay(latest)}. {yesHelp}
        </p>
      ) : (
        <>
          <Controller
            control={form.control}
            name="answer"
            rules={{ validate: (value) => value !== "" || "Escolha Sim ou Não." }}
            render={({ field: { onChange, ...field } }) => (
              <RadioField
                {...field}
                legend={`Guardar os dados por causa ${many ? "destes negócios" : "deste negócio"}?`}
                error={errors.answer?.message}
                onValueChange={(value) => {
                  onChoose();
                  onChange(value);
                }}
                options={[
                  { value: "yes", label: `Sim, guardar até ${formatDay(latest)}`, description: yesHelp },
                  {
                    value: "no",
                    label: "Não, seguir com o pedido",
                    description: `${effectOfNo()} Vale para o pedido inteiro, mesmo que outro negócio seja fechado depois. Até os dados serem apagados, dá para mudar para Sim.`,
                  },
                ]}
              />
            )}
          />
          <div id={`${id}-effect`} role="status">
            {answer === "no" && erasesNow && (
              <Alert role="presentation">
                <TriangleAlert className="text-warning!" aria-hidden />
                <AlertDescription className="text-foreground">
                  <strong className="font-semibold">{erasure}</strong>
                </AlertDescription>
              </Alert>
            )}
          </div>
          {answer === "no" && (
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
        </>
      )}
      <FormSheetFooter
        destructive={answer === "no" && erasesNow}
        dirty={isDirty}
        pending={isSubmitting}
        pendingLabel="Enviando…"
        describedBy={`${id}-effect`}
      >
        {toYes ? "Guardar os dados" : answer === "no" && erasesNow ? "Responder e apagar" : "Responder"}
      </FormSheetFooter>
    </form>
  );
}
