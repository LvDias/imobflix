"use client";

import { ChevronDown, CircleAlert, CircleCheck, CircleOff, Clock, History } from "lucide-react";
import { useId, useRef, useState } from "react";
import { formatDateTime } from "@/components/shared/date-time";
import { LoadMore } from "@/components/shared/load-more";
import { formatMoney } from "@/components/shared/money";
import { useRowNote } from "@/components/shared/record-rows";
import { shownElement } from "@/components/shared/shown-element";
import { StatusBadge, type Status } from "@/components/shared/status-badge";
import { useLostReading } from "@/components/shared/use-lost-reading";
import { Value, Values } from "@/components/shared/values";
import { Button } from "@/components/ui/button";
import { useCanChangeProperty } from "@/features/customers/shared/api/use-property-access";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useFileTab } from "@/features/customers/shared/components/use-file-tab";
import { useDocumentSheet, type DocumentSheet } from "@/features/customers/shared/components/use-lost-documents";
import { savedPercentage } from "@/features/customers/shared/schemas/fee";
import {
  authorizationFileAddress,
  useAuthorizationChanges,
  useAuthorizations,
  useAuthorizationSituation,
  useAuthorizationWrites,
  type Authorization,
  type AuthorizationChange,
  type Purpose,
  type Situation,
  type Standing,
} from "../api/use-authorizations";
import { usePropertyOwners, type Property, type PropertyOwner } from "../api/use-property";
import { AuthorizationForm, EndingForm, purposeTexts, SignedFileForm, type AuthorizationStart } from "./authorization-forms";
import { Gone, PropertySheet } from "./property-form";
import { PersonName, personId } from "./person-name";

type OfferedProperty = Property & { purpose: Purpose };
type Section = { id: string; title: string; property: OfferedProperty };
type Heading = React.RefObject<HTMLHeadingElement | null>;

const standings: Record<Standing, Status> = {
  scheduled: { label: "Ainda não começou", icon: Clock, tone: "muted" },
  in_force: { label: "Em vigor", icon: CircleCheck, tone: "success" },
  expiring: { label: "Vence em breve", icon: Clock, tone: "warning" },
  expired: { label: "Vencida", icon: CircleAlert, tone: "destructive" },
  ended: { label: "Encerrada", icon: CircleOff, tone: "muted" },
  replaced: { label: "Substituída", icon: History, tone: "muted" },
};

const changeTexts: Record<Exclude<AuthorizationChange["kind"], "corrected">, string> = {
  registered: "Autorização registrada",
  file_sent: "Arquivo assinado enviado",
  file_replaced: "Arquivo assinado trocado",
  ended: "Último dia definido",
};
const fieldTexts: Record<AuthorizationChange["fields"][number], string> = {
  signers: "quem autorizou",
  given_to: "a quem foi dada",
  purpose: "finalidade",
  exclusivity: "exclusividade",
  start: "início",
  end: "fim",
  fee: "honorários",
};

export function AuthorizationSection({ property, ...section }: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const seesAll = useCanSeeDocuments();
  const sheets = {
    registering: useDocumentSheet(headingRef),
    correcting: useDocumentSheet(headingRef),
    ending: useDocumentSheet(headingRef),
    sending: useDocumentSheet(headingRef),
  };
  const situation = useAuthorizationSituation(property);
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <RecordBlock query={situation} headingRef={headingRef} what="a situação da autorização">
        {(rows) => <Situations rows={rows} seesAll={seesAll} />}
      </RecordBlock>
      {seesAll && <Authorizations property={property} headingRef={headingRef} sheets={sheets} />}
    </RecordSection>
  );
}

function rowText({ standing, starts_on, last_day }: Situation) {
  if (!standing || !starts_on) return "Sem autorização";
  if (standing === "scheduled") return `Começa em ${formatDay(starts_on)}`;
  if (standing === "expired") return `Vencida${last_day ? ` em ${formatDay(last_day)}` : ""}`;
  if (standing === "expiring") return `Vence em breve${last_day ? `, em ${formatDay(last_day)}` : ""}`;
  if (standing === "in_force") return last_day ? `Até ${formatDay(last_day)}` : "Prazo indeterminado";
  return standings[standing].label;
}

function Situations({ rows, seesAll }: { rows: Situation[]; seesAll: boolean }) {
  useRowNote(
    rows
      .map((row) => (rows.length > 1 ? `${purposeTexts[row.purpose]}: ${rowText(row)}` : rowText(row)))
      .join(" · "),
    rows.some(({ standing }) => !standing || standing === "expired" || standing === "expiring"),
  );
  // For who sees the authorization itself, below, the only purpose of a property says nothing new.
  const shown = rows.filter(({ standing }) => !seesAll || rows.length > 1 || !standing);
  if (shown.length === 0) return null;
  return (
    <ul className="space-y-2 text-sm">
      {shown.map(({ purpose, standing, starts_on, last_day }) => (
        <li key={purpose} className="flex flex-wrap items-center gap-x-3 gap-y-1">
          {rows.length > 1 && <span className="font-semibold">{purposeTexts[purpose]}</span>}
          {standing && starts_on ? (
            <>
              <StatusBadge status={standings[standing]} />
              <span className="tabular-nums">
                {last_day
                  ? `De ${formatDay(starts_on)} a ${formatDay(last_day)}`
                  : `Desde ${formatDay(starts_on)}, prazo indeterminado`}
              </span>
            </>
          ) : (
            <span>Sem autorização para anunciar</span>
          )}
        </li>
      ))}
    </ul>
  );
}

function Authorizations({
  property,
  headingRef,
  sheets: { registering, correcting, ending, sending },
}: {
  property: OfferedProperty;
  headingRef: Heading;
  sheets: Record<"registering" | "correcting" | "ending" | "sending", DocumentSheet>;
}) {
  const query = useAuthorizations(property.id);
  const owners = usePropertyOwners(property);
  const canWrite = useCanChangeProperty(property);
  // The sheets are out of the list: what is typed stays when a new reading moves the authorization, or takes its buttons.
  const [chosen, setChosen] = useState<Authorization>();
  const [showsEarlier, setShowsEarlier] = useState(false);
  const isRead = Boolean(query.data && owners.data);
  useLostReading(registering, isRead, headingRef);
  useLostReading(correcting, isRead, headingRef);
  useLostReading(ending, isRead, headingRef);
  useLostReading(sending, isRead, headingRef);

  async function reload(id?: string): Promise<AuthorizationStart | undefined> {
    const [list, people] = await Promise.all([
      query.refetch({ throwOnError: true }),
      owners.refetch({ throwOnError: true }),
    ]);
    if (!list.data || !people.data) return;
    const authorization = list.data.find((one) => one.id === id);
    // Gone, for example with the data of who gave it: a correction must not become a new one.
    if (id && !authorization) throw new Gone("Esta autorização não existe mais. O que você digitou não foi salvo.");
    return startOf(people.data.owners, list.data, authorization);
  }
  const reloadChosen = async () => (await reload(chosen?.id))?.authorization;

  return (
    <>
      <RecordBlock query={query} headingRef={headingRef} what="as autorizações">
        {(all) => {
          const earlier = all.filter(({ is_changeable }) => !is_changeable);
          const draw = (authorization: Authorization) => (
            <AuthorizationItem
              key={authorization.id}
              authorization={authorization}
              canCorrect={Boolean(owners.data)}
              propertyId={property.id}
              canWrite={canWrite}
              headingRef={headingRef}
              onOpen={(sheet, opener) => {
                setChosen(authorization);
                ({ correcting, ending, sending })[sheet].show(opener);
              }}
            />
          );
          const hasOwner = owners.data?.owners.some(({ is_removed }) => !is_removed);
          return (
            <>
              {all.length > earlier.length && (
                <ul className="divide-y">{all.filter(({ is_changeable }) => is_changeable).map(draw)}</ul>
              )}
              {canWrite && owners.isError && !owners.data && (
                <p className="text-sm text-muted-foreground">
                  Para registrar uma autorização, é preciso carregar os proprietários.
                </p>
              )}
              {canWrite && owners.data && !hasOwner && (
                <div className="space-y-2">
                  <p className="text-sm text-muted-foreground">
                    Para registrar uma autorização, adicione antes um proprietário ao imóvel.
                  </p>
                  <Button
                    variant="outline"
                    className="h-11 md:h-9"
                    onClick={() => shownElement("#proprietarios")?.focus()}
                  >
                    Ir para Proprietários
                  </Button>
                </div>
              )}
              {canWrite && owners.data && hasOwner && (
                <Button
                  variant="outline"
                  className="h-11 w-fit md:h-9"
                  onClick={(event) => registering.show(event.currentTarget)}
                >
                  Registrar autorização
                </Button>
              )}
              {earlier.length > 0 && (
                <div className="space-y-4 border-t pt-4">
                  <Button
                    variant="outline"
                    className="h-11 w-fit md:h-9"
                    aria-expanded={showsEarlier}
                    onClick={() => setShowsEarlier(!showsEarlier)}
                  >
                    Autorizações anteriores ({earlier.length})
                    <ChevronDown className={showsEarlier ? "rotate-180" : undefined} aria-hidden />
                  </Button>
                  {showsEarlier && <ul className="divide-y">{earlier.map(draw)}</ul>}
                </div>
              )}
            </>
          );
        }}
      </RecordBlock>
      {query.data && owners.data && (
        <PropertySheet
          title="Registrar autorização"
          data={startOf(owners.data.owners, query.data)}
          reload={() => reload()}
          control={registering}
        >
          {(props) => <AuthorizationForm {...props} propertyId={property.id} purpose={property.purpose} />}
        </PropertySheet>
      )}
      {chosen && query.data && owners.data && (
        <PropertySheet
          key={chosen.id}
          title="Corrigir autorização"
          data={startOf(owners.data.owners, query.data, chosen)}
          reload={() => reload(chosen.id)}
          control={correcting}
        >
          {(props) => <AuthorizationForm {...props} propertyId={property.id} purpose={property.purpose} />}
        </PropertySheet>
      )}
      {chosen && (
        <>
          <PropertySheet key={`ending ${chosen.id}`} title="Encerrar autorização" data={chosen} reload={reloadChosen} control={ending}>
            {(props) => <EndingForm {...props} propertyId={property.id} />}
          </PropertySheet>
          <PropertySheet key={`sending ${chosen.id}`} title="Arquivo assinado" data={chosen} reload={reloadChosen} control={sending}>
            {(props) => <SignedFileForm {...props} propertyId={property.id} />}
          </PropertySheet>
        </>
      )}
    </>
  );
}

const startOf = (owners: PropertyOwner[], all: Authorization[], authorization?: Authorization): AuthorizationStart => ({
  owners,
  authorization,
  takesPlace: !authorization && all.some(({ is_changeable }) => is_changeable),
});

function peopleText(removed: number) {
  return removed === 1 ? "Uma pessoa teve os dados apagados." : `${removed} pessoas tiveram os dados apagados.`;
}

function feeText({ fee_cents, fee_percentage }: Authorization) {
  if (typeof fee_cents === "number") return `R$ ${formatMoney(fee_cents)}`;
  return fee_percentage && `${savedPercentage(fee_percentage)}%`;
}

function AuthorizationItem({
  authorization,
  canCorrect,
  propertyId,
  canWrite,
  headingRef,
  onOpen,
}: {
  authorization: Authorization;
  canCorrect: boolean;
  propertyId: string;
  canWrite: boolean;
  headingRef: Heading;
  onOpen: (sheet: "correcting" | "ending" | "sending", opener: HTMLElement) => void;
}) {
  const { id, ended_on, ends_on, exclusive_until, file, is_changeable, is_exclusive, purpose, standing, starts_on } =
    authorization;
  const [showsChanges, setShowsChanges] = useState(false);
  const { readAgain } = useAuthorizationWrites(propertyId);
  const { opening, open } = useFileTab(() => authorizationFileAddress(propertyId, id), readAgain);
  const about = `da autorização para ${purposeTexts[purpose].toLowerCase()} de ${formatDay(starts_on)}`;
  const button = "h-11 aria-disabled:opacity-50 md:h-9";
  const [showsMore, setShowsMore] = useState(false);
  const moreId = useId();
  const canChange = canWrite && is_changeable;
  const canEnd = canChange && standing !== "scheduled";
  // "Histórico" alone does not need a button to show it.
  const hasMore = canEnd || (canChange && canCorrect) || (canWrite && Boolean(file));
  const send = (
    <Button variant="outline" className={button} onClick={(event) => onOpen("sending", event.currentTarget)}>
      {file ? "Trocar arquivo" : "Enviar arquivo"}{" "}
      <span className="sr-only">{about}</span>
    </Button>
  );

  useRowNote(is_changeable && !file && "Falta o arquivo assinado", true);
  return (
    <li className="space-y-4 py-4 first:pt-0 last:pb-0">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <h3 className="text-sm font-semibold">{purposeTexts[purpose]}</h3>
        <StatusBadge status={standings[standing]} />
      </div>
      <Values>
        <Value label="Início">{formatDay(starts_on)}</Value>
        <Value label="Fim">{ends_on ? formatDay(ends_on) : "Prazo indeterminado"}</Value>
        {ended_on && <Value label={standing === "ended" ? "Encerrada, com último dia em" : "Último dia"}>{formatDay(ended_on)}</Value>}
        <Value label="Quem autorizou">
          {authorization.signers.map((signer) => (
            <span key={personId(signer)} className="block">
              <PersonName person={signer} />
            </span>
          ))}
          {authorization.removed_signers > 0 && (
            <span className="block text-muted-foreground">{peopleText(authorization.removed_signers)}</span>
          )}
        </Value>
        <Value label="A quem foi dada">{authorization.given_to}</Value>
        <Value label="Exclusiva">
          {is_exclusive ? (exclusive_until ? `Sim, até ${formatDay(exclusive_until)}` : "Sim") : "Não"}
        </Value>
        <Value label="Honorários combinados">{feeText(authorization)}</Value>
        <Value label="Arquivo assinado" wide>
          {file ? file.file_name : "Falta o arquivo assinado."}
        </Value>
      </Values>
      {file && <p className="text-sm text-muted-foreground">Cada abertura fica registrada na auditoria.</p>}
      <div className="flex flex-wrap gap-2">
        {/* One place for both: who has just sent the file keeps the focus in it. */}
        {file ? (
          <Button variant="outline" className={button} aria-disabled={opening} onClick={open}>
            {opening ? "Abrindo…" : "Abrir arquivo"}{" "}
            <span className="sr-only">{about} (nova aba)</span>
          </Button>
        ) : (
          canWrite && send
        )}
        {hasMore && (
          <Button
            variant="outline"
            className={button}
            aria-expanded={showsMore}
            aria-controls={moreId}
            onClick={() => setShowsMore(!showsMore)}
          >
            Mais ações{" "}<span className="sr-only">{about}</span>
          </Button>
        )}
      </div>
      {/* Only hidden: the focus comes back to the button that opened a sheet. */}
      <div id={moreId} hidden={hasMore && !showsMore} className="space-y-4">
        <div className="flex flex-wrap gap-2">
          {canWrite && file && send}
          {canChange && canCorrect && (
            <Button variant="outline" className={button} onClick={(event) => onOpen("correcting", event.currentTarget)}>
              Corrigir{" "}<span className="sr-only">dados {about}</span>
            </Button>
          )}
          {canEnd && (
            <Button variant="outline" className={button} onClick={(event) => onOpen("ending", event.currentTarget)}>
              {ended_on ? "Mudar último dia" : "Encerrar"}{" "}
              <span className="sr-only">{about}</span>
            </Button>
          )}
          <Button
            variant="outline"
            className={button}
            aria-expanded={showsChanges}
            onClick={() => setShowsChanges(!showsChanges)}
          >
            Histórico{" "}<span className="sr-only">{about}</span>
            <ChevronDown className={showsChanges ? "rotate-180" : undefined} aria-hidden />
          </Button>
        </div>
        {showsChanges && <Changes propertyId={propertyId} id={id} headingRef={headingRef} />}
      </div>
    </li>
  );
}

function changeText({ kind, fields }: AuthorizationChange) {
  if (kind !== "corrected") return changeTexts[kind];
  return `Corrigido: ${fields.map((field) => fieldTexts[field]).join(", ")}`;
}

function Changes({ propertyId, id, headingRef }: { propertyId: string; id: string; headingRef: Heading }) {
  const listRef = useRef<HTMLOListElement>(null);
  const query = useAuthorizationChanges(propertyId, id);
  return (
    <RecordBlock query={query} headingRef={headingRef} what="as alterações">
      {({ rows }) => (
        <>
          <ol ref={listRef} className="divide-y">
            {rows.map((change) => (
              <li key={change.id} tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0 last:pb-0">
                <p>{changeText(change)}</p>
                <p className="text-muted-foreground wrap-anywhere">
                  {change.changed_by?.name ?? "Autor não disponível"},{" "}
                  <time dateTime={change.changed_at}>{formatDateTime(change.changed_at)}</time>
                </p>
              </li>
            ))}
          </ol>
          <LoadMore query={query} listRef={listRef}>
            Carregar mais
          </LoadMore>
        </>
      )}
    </RecordBlock>
  );
}
