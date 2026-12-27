"use client";

import { Circle, CircleCheck, CircleX, Clock, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { cn } from "cn";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { formatDateTime } from "@/components/shared/date-time";
import { failureText, focusOnMount, isStale, isTermsOutdated, maybeDone } from "@/components/shared/failure-text";
import { FieldProblem } from "@/components/shared/field-problem";
import { Fold } from "@/components/shared/fold";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { staleVersion } from "@/components/shared/messages";
import { SupportContact } from "@/components/shared/support-contact";
import { TermsRefusal } from "@/components/shared/terms-watch";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useAskCreciCheck, useIsAskingCreciCheck, useIsFileBusy, useRemoveFile, type Profile } from "../api/use-profile";
import { missingItems, onCheckDay, reasonText, type CreciCheck } from "./creci-check";
import { lateRemovalFailure, removalFailure, useFollowedWrite } from "./photo-field";
import { StaleVersion } from "./step-form";
import { StepLink, type OpenStep } from "./step-link";
import { isInactive, savedStep, situations } from "./steps";
import { useOnScreen } from "./use-on-screen";

const lateId = "late-creci-check";

function look(check: CreciCheck) {
  const on = onCheckDay(check);
  switch (check.state) {
    case "waiting":
      return { Icon: Clock, title: `Conferência pedida${on}` };
    case "request_changed":
      return { Icon: TriangleAlert, tone: "text-warning", title: "O pedido saiu da fila" };
    case "checked":
      return { Icon: CircleCheck, tone: "text-success", title: `CRECI conferido${on}` };
    case "data_changed":
      return { Icon: TriangleAlert, tone: "text-warning", title: "A conferência não vale mais" };
    case "refused":
      return { Icon: CircleX, tone: "text-destructive", title: "Não conseguimos conferir" };
    case "suspended":
      return { Icon: CircleX, tone: "text-destructive", title: `Conferência suspensa${on}` };
    default:
      return { Icon: Circle, title: "CRECI ainda não conferido" };
  }
}

function askFailure(error: Error) {
  if (isUnconfirmed(error)) return maybeDone(error, "o pedido foi enviado", "confira aqui antes de repetir");
  if (error instanceof ApiError && error.status === 429) return "Você já pediu várias vezes hoje. Tente de novo amanhã.";
  return failureText(error);
}

// For who already left the step.
function lateAskFailure(error: Error) {
  return isUnconfirmed(error)
    ? maybeDone(error, "o pedido de conferência do CRECI foi enviado", "confira em Perfil, etapa CRECI, antes de repetir")
    : `O pedido de conferência do CRECI não foi enviado. ${askFailure(error)} Para tentar de novo, abra Perfil, etapa CRECI.`;
}

// Of the text of the question, below. The same as CONSENT_VERSION, in creci_check.rs of the server: another text changes both.
const consentVersion = 1;

export function CreciCheckCard({
  profile,
  check,
  dirty,
  onReload,
  onOpen,
}: {
  profile: Profile;
  check: CreciCheck;
  dirty: boolean;
  onReload: () => Promise<void>;
  onOpen: OpenStep;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  // What the person saw when the step opened. A newer one, read since, is refused until they reload.
  const [versions] = useState(() => ({
    identification_version: savedStep(profile, "identification")?.version ?? 0,
    creci_version: savedStep(profile, "creci")?.version ?? 0,
  }));
  const request = useAskCreciCheck();
  const isAsking = useIsAskingCreciCheck();
  const removal = useRemoveFile("creci-card");
  const followRemoval = useFollowedWrite("creci-card");
  const isPhotoBusy = useIsFileBusy("creci-card");
  const isOnScreen = useOnScreen();
  const { closed, onClosed } = useWhenClosed();
  const [failure, setFailure] = useState<{ error: Error; state: string }>();
  const [refused, setRefused] = useState<{ item: string; profile: Profile }>();
  const [isHistoryOpen, setIsHistoryOpen] = useState(false);

  // The button that had the focus leaves with the state.
  const wasAsked = useRef(false);
  useEffect(() => {
    if (!wasAsked.current) return;
    wasAsked.current = false;
    if (document.activeElement === document.body) headingRef.current?.focus();
  }, [check.state]);

  async function ask() {
    const questionClosed = closed();
    wasAsked.current = true;
    setFailure(undefined);
    setRefused(undefined);
    try {
      await request.mutateAsync({ ...versions, consent_version: consentVersion });
      toast.dismiss(lateId);
      toast.success("Pedido enviado.");
    } catch (error) {
      if (!(error instanceof Error)) return;
      if (!isOnScreen.current) {
        toast.error(lateAskFailure(error), { ...lastingNotice, id: lateId });
        return;
      }
      const item = error instanceof ApiError && error.status === 422 ? error.detail?.field : undefined;
      if (item && missingItems[item]) {
        await questionClosed;
        setRefused({ item, profile });
      } else setFailure({ error, state: check.state });
    }
  }

  const { Icon, tone, title } = look(check);
  const canAsk = check.state !== "waiting" && check.state !== "checked";
  // Until the profile is read again, what the API said is missing is known only from its refusal.
  const missing =
    refused?.profile === profile && !check.missing.includes(refused.item) ? [refused.item, ...check.missing] : check.missing;
  // After another state, the card itself is the answer.
  const removalError = profile.private.has_creci_card ? removal.error : null;
  const shownFailure = failure && (isStale(failure.error) || failure.state === check.state) ? failure.error : undefined;

  return (
    <Card className="mb-8 gap-3 p-4 lg:grid lg:grid-cols-[minmax(0,1fr)_auto] lg:items-start">
      <div className="min-w-0 space-y-3 text-sm">
        <h3 ref={headingRef} tabIndex={-1} className="font-semibold">
          Conferência do CRECI
        </h3>
        <p role="status" className="flex items-start gap-2 font-semibold">
          <Icon className={cn("mt-0.5 size-4 shrink-0", tone)} aria-hidden />
          <span className="min-w-0 wrap-anywhere">{title}</span>
        </p>
        <StateText profile={profile} check={check} isComplete={missing.length === 0} />
        {canAsk && missing.length > 0 && (
          <Missing profile={profile} missing={missing} focused={refused?.item} onOpen={onOpen} />
        )}
        {canAsk && dirty && <p>Salve esta etapa para pedir a conferência.</p>}
        {canAsk && !dirty && missing.length === 0 && isPhotoBusy && (
          <p>Espere a foto da carteira terminar de salvar para pedir.</p>
        )}
      </div>
      {canAsk && !dirty && missing.length === 0 && !isPhotoBusy && (
        <ConfirmDialog
          trigger={
            <Button
              type="button"
              className="h-11 w-full aria-disabled:opacity-50 md:h-9 lg:w-auto"
              aria-disabled={isAsking}
            >
              {isAsking ? "Pedindo…" : check.state === "not_asked" ? "Pedir conferência" : "Pedir de novo"}
            </Button>
          }
          title="Pedir a conferência do CRECI?"
          // Another text is another `consentVersion`.
          description="Uma pessoa da nossa equipe vai abrir a foto da sua carteira e comparar nome, número, estado, tipo e situação com a consulta do conselho. Ela também vê a foto do seu perfil e parte do seu CPF ou CNPJ. Cada abertura da foto da carteira fica registrada, e você vê a data aqui."
          confirmLabel="Pedir conferência"
          destructive={false}
          onConfirm={() => void ask()}
          onClosed={onClosed}
          headingRef={headingRef}
        />
      )}
      {check.state === "checked" && profile.private.has_creci_card && (
        <Button
          type="button"
          variant="outline"
          className="h-11 w-full aria-disabled:opacity-50 md:h-9 lg:w-auto"
          aria-disabled={isPhotoBusy}
          onClick={() => {
            if (isPhotoBusy) return;
            const sending = removal.mutateAsync(undefined, {
              onSuccess: () => {
                toast.success("Foto removida.");
                headingRef.current?.focus();
              },
            });
            void followRemoval(sending, false, (error) => lateRemovalFailure(error, "creci-card"));
          }}
        >
          {removal.isPending ? "Removendo…" : "Remover a foto"}
        </Button>
      )}
      {(shownFailure || removalError) && (
        <div className="space-y-3 lg:col-span-2">
          {shownFailure &&
            (isTermsOutdated(shownFailure) ? (
              <TermsRefusal />
            ) : (
              <FormAlert>
                {isStale(shownFailure) ? (
                  <StaleVersion text={staleVersion} onReload={onReload} />
                ) : (
                  askFailure(shownFailure)
                )}
              </FormAlert>
            ))}
          {removalError && <FieldProblem>{removalFailure(removalError)}</FieldProblem>}
        </div>
      )}
      {check.history.length > 0 && (
        <div className="lg:col-span-2">
          <Fold
            title="Histórico da conferência"
            summary={check.history.length === 1 ? "1 registro" : `${check.history.length} registros`}
            isOpen={isHistoryOpen}
            onToggle={() => setIsHistoryOpen(!isHistoryOpen)}
          >
            <ul className="space-y-3 text-sm">
              {check.history.map((event, index) => (
                <li key={`${event.occurred_at}-${index}`} className="wrap-anywhere">
                  <p>{eventText(event)}</p>
                  <p className="text-muted-foreground tabular-nums">
                    {formatDateTime(event.occurred_at)} · CRECI {event.creci_number}/{event.creci_state}
                  </p>
                </li>
              ))}
            </ul>
          </Fold>
        </div>
      )}
    </Card>
  );
}

function StateText({ profile, check, isComplete }: { profile: Profile; check: CreciCheck; isComplete: boolean }) {
  const { data: user } = useCurrentUser();
  const site = user?.site_enabled ? ", como o seu site," : "";
  const reason = reasonText(check);
  const situation = profile.public.creci.status;
  const barred = check.is_barred && (
    <p>O que depende da conferência{site} está fora do ar até uma nova conferência aprovada.</p>
  );
  switch (check.state) {
    case "waiting":
      return (
        <>
          {barred}
          <p>Você recebe um e-mail quando terminar. Pode continuar usando o sistema.</p>
          <p>Se você mudar o nome, o CPF ou CNPJ, o CRECI ou a foto da carteira, o pedido sai da fila.</p>
        </>
      );
    case "request_changed":
      return (
        <>
          <p>Você mudou os dados ou a foto depois de pedir.</p>
          {barred}
        </>
      );
    case "checked":
      return (
        <>
          <p>
            A equipe do Imobflix comparou os seus dados com a consulta do conselho nesse dia. Não substitui a certidão do
            conselho.
          </p>
          {isInactive(situation) && (
            <p>
              No seu perfil a situação está como {situations.find(({ value }) => value === situation)?.label}, então nada é
              publicado.
            </p>
          )}
          {profile.private.has_creci_card && <p>A foto da carteira não é mais necessária. Você pode remover.</p>}
        </>
      );
    case "data_changed":
      return (
        <p>
          Você mudou os dados que conferimos{onCheckDay(check)}. O que depende da conferência está fora do ar. Se foi
          engano, volte aos dados de antes e a conferência volta a valer.
        </p>
      );
    case "refused":
      return (
        <>
          {reason && <p className="wrap-anywhere">{reason}</p>}
          <p>
            Corrija e peça de novo. Se achar que erramos, <SupportContact inSentence />
          </p>
          {check.reason === "card_unreadable" ? (
            barred
          ) : (
            <p>O que depende da conferência{site} fica fora do ar até uma nova.</p>
          )}
        </>
      );
    case "suspended":
      return (
        <>
          {reason && <p className="wrap-anywhere">{reason}</p>}
          <p>
            O que depende dela{site} fica fora do ar até uma nova conferência aprovada. O resto do sistema continua igual. Se
            achar que erramos, <SupportContact inSentence />
          </p>
        </>
      );
    default:
      return (
        isComplete && (
          <p>Nossa equipe compara o seu perfil e a foto da carteira com a consulta do conselho do seu estado.</p>
        )
      );
  }
}

function Missing({
  profile,
  missing,
  focused,
  onOpen,
}: {
  profile: Profile;
  missing: string[];
  focused: string | undefined;
  onOpen: OpenStep;
}) {
  const { type, status } = profile.public.creci;
  if (type === "intern") {
    return <p>O CRECI de estagiário não permite anunciar em nome próprio, então não é conferido.</p>;
  }
  return (
    <div>
      <p>Falta para pedir:</p>
      <ul className="flex flex-col md:flex-row md:flex-wrap md:gap-x-6">
        {missing.map((code) => {
          const item = missingItems[code];
          return (
            item && (
              <li key={code}>
                <StepLink
                  ref={code === focused ? focusOnMount : undefined}
                  step={item.step}
                  field={item.field}
                  onOpen={onOpen}
                  className="inline-flex min-h-11 items-center rounded-md text-primary underline underline-offset-4"
                >
                  {item.label}
                </StepLink>
              </li>
            )
          );
        })}
      </ul>
      {isInactive(status) && <p>Só conferimos um CRECI ativo.</p>}
    </div>
  );
}

function eventText(event: CreciCheck["history"][number]): string | undefined {
  const reason = reasonText(event);
  const why = reason ? `: ${reason}` : "";
  switch (event.event) {
    case "asked":
      return "Você pediu a conferência";
    case "card_opened":
      return "A equipe do Imobflix abriu a foto da sua carteira";
    case "approved":
      return "Conferido";
    case "refused":
      return `Não conferido${why}`;
    case "suspended":
      return `Conferência suspensa${why}`;
  }
}
