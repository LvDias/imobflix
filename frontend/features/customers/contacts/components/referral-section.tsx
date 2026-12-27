"use client";

import { Ban, CircleCheck, CircleDashed, CircleX, Handshake } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { FormSheet } from "@/components/shared/form-sheet";
import { nothingYet } from "@/components/shared/record-rows";
import { StatusBadge, type Status } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { Value, Values } from "@/features/customers/shared/components/values";
import type { Contact } from "../api/use-contacts";
import {
  useMadeReferrals,
  useReferral,
  useReferralWrites,
  type MadeReferral,
  type Referral,
  type ReferralState,
} from "../api/use-referral";
import type { Customer } from "../schemas/referral";
import { ReferralForm } from "./referral-form";
import { ReferralReasonForm, reasonTitles, type ReasonStep } from "./referral-reason-form";

type Section = { id: string; title: string };
type Step = "edit" | ReasonStep;

const states: Record<ReferralState, Status> = {
  received: { label: "Recebida", icon: CircleDashed, tone: "muted" },
  in_progress: { label: "Em andamento", icon: Handshake, tone: "warning" },
  succeeded: { label: "Deu certo", icon: CircleCheck, tone: "success" },
  not_advanced: { label: "Não avançou", icon: CircleX, tone: "muted" },
  invalid: { label: "Não válida", icon: Ban, tone: "muted" },
};

const buttonClass = "h-11 w-full md:h-9 md:w-fit";

export function ReferralSection({ contact, ...section }: Section & { contact: Contact }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useReferral(contact.id);
  const sheet = useSheet(headingRef);
  const [step, setStep] = useState<Step>("edit");
  const referral = query.data;
  const details = referral?.details ?? undefined;

  function show(next: Step, opener: HTMLElement) {
    setStep(next);
    sheet.show(opener);
  }
  const button = (next: Step, text: string) => (
    <Button variant="outline" className={buttonClass} onClick={(event) => show(next, event.currentTarget)}>
      {text}
    </Button>
  );

  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      summary={referral === undefined ? undefined : referral ? "Indicação registrada" : "Nada informado"}
    >
      <RecordBlock query={query} headingRef={headingRef} what="a indicação">
        {() => (
          <>
            {referral && !details && <p className="text-sm">Indicação registrada</p>}
            {details && <Details referral={details} />}
            {!referral && button("edit", "Registrar quem indicou")}
            {details && (
              <div className="flex flex-col gap-2 md:flex-row md:flex-wrap">
                {button("edit", details.referrer.id ? "Editar indicação" : "Trocar quem indicou")}
                {details.state === "invalid"
                  ? button("validate", reasonTitles.validate)
                  : button("invalidate", reasonTitles.invalidate)}
                {button("remove", reasonTitles.remove)}
              </div>
            )}
          </>
        )}
      </RecordBlock>
      <p className="text-sm text-muted-foreground">
        Só para o seu controle. O Imobflix não avisa quem indicou e não calcula pagamento.
      </p>
      <FormSheet title={step === "edit" ? "Indicado por" : reasonTitles[step]} {...sheet.sheet}>
        <Steps step={step} contactId={contact.id} referral={details} onClose={() => sheet.sheet.onOpenChange(false)} />
      </FormSheet>
    </RecordSection>
  );
}

// The referral of when the sheet opened: another version comes only when the person asks for it.
function Steps({
  step,
  contactId,
  referral,
  onClose,
}: {
  step: Step;
  contactId: string;
  referral: Referral | undefined;
  onClose: () => void;
}) {
  const { reload } = useReferralWrites(contactId);
  const [start, setStart] = useState({ referral, reloads: 0 });
  // Outside the form: a reload after a conflict must not register the same person twice.
  const [registered, setRegistered] = useState<Customer | null>(null);

  async function onReload() {
    const now = await reload();
    const details = now?.details ?? undefined;
    const fits =
      step === "edit"
        ? !now || details
        : details && (step === "remove" || (details.state === "invalid") === (step === "validate"));
    if (fits) return setStart(({ reloads }) => ({ referral: details, reloads: reloads + 1 }));
    toast.error("A indicação mudou. A página já mostra a versão atual.");
    onClose();
  }

  const form = { contactId, onSaved: onClose, onReload };
  if (step === "edit") {
    return (
      <ReferralForm
        key={start.reloads}
        {...form}
        referral={start.referral}
        registered={registered}
        onRegistered={setRegistered}
      />
    );
  }
  return start.referral && <ReferralReasonForm key={start.reloads} {...form} step={step} referral={start.referral} />;
}

function Details({ referral }: { referral: Referral }) {
  const { invalid_reason, is_old, note, recorded_at, recorded_by, referrer, registered_on, state } = referral;
  const { date, time } = localDateTime(recorded_at);
  return (
    <>
      <Values>
        <Value label="Quem indicou">
          {referrer.id ? (
            <Link href={`/clientes/${referrer.id}`} className="text-primary underline">
              {referrer.name}
            </Link>
          ) : (
            referrer.name
          )}
        </Value>
        <Value label="Situação">
          <StatusBadge status={states[state]} />
        </Value>
        {state === "invalid" && invalid_reason && (
          <Value label="Por que não vale" wide>
            {invalid_reason}
          </Value>
        )}
        {note && (
          <Value label="Observação" wide>
            {note}
          </Value>
        )}
      </Values>
      <p className="text-sm text-muted-foreground wrap-anywhere">
        Registrada em{" "}
        <time dateTime={recorded_at}>
          {formatDay(date)}, às {time}
        </time>
        {recorded_by && `, por ${recorded_by}`}.
      </p>
      {registered_on && <p className="text-sm">Este cliente já estava cadastrado em {formatDay(registered_on)}.</p>}
      {is_old && <p className="text-sm">Indicação de mais de 12 meses. Confira se ainda vale.</p>}
    </>
  );
}

export function MadeReferralsBlock({ contactId, ...section }: Section & { contactId: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const query = useMadeReferrals(contactId);
  const counts = query.data && madeText(query.data);
  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      summary={query.data && (query.data.total === 0 ? nothingYet : counts)}
    >
      <RecordBlock query={query} headingRef={headingRef} what="as indicações">
        {({ rows, total }) =>
          total === 0 ? (
            <p className="text-sm text-muted-foreground">Nenhuma indicação para mostrar.</p>
          ) : (
            <>
              <p className="text-sm">{counts}</p>
              <ul ref={listRef} className="divide-y">
                {rows.map((made) => (
                  <MadeRow key={made.id} made={made} />
                ))}
              </ul>
              <LoadMore query={query} listRef={listRef}>
                Carregar mais
              </LoadMore>
            </>
          )
        }
      </RecordBlock>
    </RecordSection>
  );
}

const madeText = ({ total, succeeded }: { total: number; succeeded: number }) =>
  `${total} ${total === 1 ? "indicação" : "indicações"} · ${succeeded} ${succeeded === 1 ? "deu" : "deram"} certo`;

function MadeRow({ made: { id, name, recorded_at, state } }: { made: MadeReferral }) {
  return (
    <li tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0">
      <p>
        <Link href={`/clientes/${id}`} className="text-primary underline wrap-anywhere">
          {name}
        </Link>
      </p>
      <p className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <time dateTime={recorded_at} className="tabular-nums">
          {formatDay(localDateTime(recorded_at).date)}
        </time>
        <StatusBadge status={states[state]} />
      </p>
    </li>
  );
}
