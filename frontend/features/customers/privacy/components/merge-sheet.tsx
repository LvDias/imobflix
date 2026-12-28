"use client";

import { useQueryClient } from "@tanstack/react-query";
import { cn } from "cn";
import { useRef, useState } from "react";
import { readSoon } from "@/components/shared/as-asked";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormSheet, FormSheetFooter, isUnconfirmed } from "@/components/shared/form-sheet";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { RadioField } from "@/components/shared/radio-field";
import { shownElement } from "@/components/shared/shown-element";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { announceErasure, type Erasure } from "@/features/customers/shared/api/erasure";
import { searchContacts } from "@/features/customers/shared/api/contacts";
import { useAllMembers } from "@/features/customers/shared/api/use-members";
import { useIsInAgency, whoLosesAccess } from "@/features/customers/shared/api/use-ownership";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { ContactSearch } from "@/features/customers/shared/components/contact-search";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
import { MemberName, MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import type { MergeSheetType, Person } from "@/features/customers/shared/components/privacy-slots";
import { ApiError } from "@/lib/api/client";
import { useMediaQuery } from "@/lib/use-media-query";
import { isThere, mergeContacts, useComparison, type Compared, type Contact, type DealLink } from "../api/use-privacy";
import { DealTabLink } from "./deal-tab-link";
import { mergeRows, type MergeRow } from "./merge-rows";
import { useFinalWrite } from "./use-final-write";
import { useFreshOnReturn } from "./use-fresh-on-return";

const oppositeSides = "Os dois estão no mesmo negócio, um comprando e outro vendendo. Ajuste os participantes antes de unir.";
const joinsReferrals =
  "Se os dois tiverem quem os indicou, fica a indicação válida mais antiga. Se um indicou o outro, essa indicação é apagada.";
const joinsPropertyReferrals = "Se um indicou um imóvel do outro, essa indicação também é apagada.";
const joinsSearches = "Se os dois tiverem o que procuram preenchido, fica o do cadastro mantido.";
const notThere = () => new ApiError(new Response(null, { status: 404 }));
const isMissing = (error: unknown) => error instanceof ApiError && error.status === 404;
const countDeals = (deals: number) => (deals === 1 ? "1 negócio" : `${deals} negócios`);

type Choice = { kept: Compared; discarded: Compared; keepsCurrent: boolean };

export const MergeSheet: MergeSheetType = ({ contact, other, sheet }) => {
  const busyRef = useRef(false);
  const opening = useFreshOnReturn(busyRef);
  return (
    <FormSheet
      title="Unir cadastros"
      {...sheet}
      onOpenChange={(open) => {
        if (!busyRef.current) sheet.onOpenChange(open);
      }}
    >
      <Steps key={opening} contact={contact} other={other} busyRef={busyRef} />
    </FormSheet>
  );
};

function StepTitle({ id, children }: { id?: string; children: React.ReactNode }) {
  return (
    <h3 id={id} ref={focusOnMount} tabIndex={-1} className="text-base font-semibold">
      {children}
    </h3>
  );
}

function Steps({ contact, other, busyRef }: { contact: Person; other?: Person; busyRef: React.RefObject<boolean> }) {
  const [picked, setPicked] = useState(other);
  const [choosing, setChoosing] = useState(!other);
  const [keptId, setKeptId] = useState(contact.id);

  if (choosing || !picked) {
    return (
      <PersonStep
        contact={contact}
        picked={picked}
        onPick={(person) => {
          if (person.id !== picked?.id) setKeptId(contact.id);
          setPicked(person);
          setChoosing(false);
        }}
      />
    );
  }
  return (
    <ResultStep
      contactId={contact.id}
      otherId={picked.id}
      keptId={keptId}
      onKeep={setKeptId}
      onBack={() => setChoosing(true)}
      busyRef={busyRef}
    />
  );
}

function PersonStep({
  contact,
  picked,
  onPick,
}: {
  contact: Person;
  picked: Person | undefined;
  onPick: (person: Person) => void;
}) {
  const searchRef = useRef<HTMLInputElement>(null);
  const [missing, setMissing] = useState(false);
  const inAgency = useIsInAgency();
  const canManage = useCanManagePrivacy();
  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (picked) return onPick(picked);
        setMissing(true);
        searchRef.current?.focus();
      }}
    >
      <StepTitle>Quem é a mesma pessoa?</StepTitle>
      <p className="text-sm wrap-anywhere">Escolha o outro cadastro de {contact.name}.</p>
      {inAgency && !canManage && <p className="text-sm">Só dá para unir clientes que você trouxe.</p>}
      {picked && (
        <p className="text-sm wrap-anywhere">
          Escolhido: <span className="font-semibold">{picked.name}</span>
        </p>
      )}
      <ContactSearch
        ref={searchRef}
        search={async (query, signal) => (await searchContacts(query, signal)).filter(({ id }) => id !== contact.id)}
        onPick={onPick}
        error={missing ? "Escolha o outro cadastro." : undefined}
      />
      <FormSheetFooter dirty={false} pending={false}>
        Continuar
      </FormSheetFooter>
    </form>
  );
}

type Failure = { text: string; deal?: DealLink };

function ResultStep({
  contactId,
  otherId,
  keptId,
  onKeep,
  onBack,
  busyRef,
}: {
  contactId: string;
  otherId: string;
  keptId: string;
  onKeep: (id: string) => void;
  onBack: () => void;
  busyRef: React.RefObject<boolean>;
}) {
  const { canRead: readsProperties, matchesCustomers } = usePropertyAccess();
  const referralsText = readsProperties ? `${joinsReferrals} ${joinsPropertyReferrals}` : joinsReferrals;
  const queryClient = useQueryClient();
  const query = useComparison(contactId, otherId);
  const [current, other] = query.data?.compared ?? [];
  const inAgency = Boolean(current?.contact.origin);
  const members = useAllMembers(inAgency);
  const { pending, run } = useFinalWrite("Unir cadastros", busyRef);
  const landingRef = useRef<HTMLElement>(null);
  const [failure, setFailure] = useState<Failure>();
  const [asked, setAsked] = useState<Choice>();
  const [asking, setAsking] = useState(false);
  const [changes, setChanges] = useState(0);

  const back = (
    <Button
      type="button"
      variant="outline"
      className="h-11 w-fit aria-disabled:opacity-50 md:h-9"
      aria-disabled={pending}
      onClick={() => {
        if (!pending) onBack();
      }}
    >
      Voltar
    </Button>
  );

  if (isMissing(query.error) || query.data?.compared.some(({ contact }) => contact.anonymized_on)) {
    return (
      <div className="space-y-6">
        <StepTitle>Não encontramos um dos cadastros</StepTitle>
        <p className="text-sm">Ele pode ter sido removido ou unido a outro cadastro.</p>
        {back}
      </div>
    );
  }
  if (current && other && (current.contact.origin?.owner_id ?? null) !== (other.contact.origin?.owner_id ?? null)) {
    return (
      <div className="space-y-6">
        <StepTitle id="origens-diferentes">Estes cadastros têm origens diferentes e não podem ser unidos.</StepTitle>
        <MemberNamesFailure focusTitle={() => shownElement("#origens-diferentes")?.focus()} />
        <div className="space-y-2 text-sm wrap-anywhere">
          {[current, other].map(({ contact: { id, name, origin } }) => (
            <p key={id}>
              {name}: {origin?.owner_id ? <>trazido por <MemberName id={origin.owner_id} /></> : "da imobiliária"}.
            </p>
          ))}
        </div>
        {back}
      </div>
    );
  }
  const keepsCurrent = keptId === contactId;
  // Who loses access depends on the members: the result comes whole, or not yet.
  const waitsForMembers = inAgency && members.isPending;
  let choice: Choice | undefined;
  if (current && other && !waitsForMembers) {
    choice = keepsCurrent
      ? { kept: current, discarded: other, keepsCurrent }
      : { kept: other, discarded: current, keepsCurrent };
  }
  const lost = choice && lostAccess(choice, members.data);

  function fail(next: Failure) {
    landingRef.current = null;
    setFailure(next);
  }

  function merge(kept: Contact, discarded: Contact) {
    setFailure(undefined);
    let bothThere = false;
    const gone: Erasure = { id: discarded.id, reason: "merged" };
    void run(
      gone,
      async () => {
        const { oppositeIn } = await mergeContacts(kept, discarded).catch(async (error: unknown) => {
          if (!(error instanceof Error) || !isUnconfirmed(error)) throw error;
          const [keptIsThere, discardedIsThere] = await Promise.all([isThere(kept.id), isThere(discarded.id)]);
          // One is gone, and nobody knows by whom: the page leaves, and the other tabs forget it, as after a 404.
          if (keptIsThere === false && discardedIsThere === false) announceErasure({ id: kept.id, reason: "merged" });
          else if (keptIsThere === false) gone.id = kept.id;
          if (keptIsThere === false || discardedIsThere === false) throw notThere();
          bothThere = Boolean(keptIsThere && discardedIsThere);
          throw error;
        });
        if (oppositeIn) return { text: oppositeSides, show: () => fail({ text: oppositeSides, deal: oppositeIn }) };
        return { path: `/clientes/${kept.id}`, notice: "Cadastros unidos." };
      },
      async (error) => {
        if (error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused") {
          const isError = await readSoon(() => query.refetch()).then((read) => read.isError, () => true);
          void queryClient.invalidateQueries({
            queryKey: ["customers"],
            predicate: ({ queryKey: [, area] }) => area !== "merge-comparison",
          });
          if (!isError) return fail({ text: "Um dos cadastros mudou. Confira o resultado de novo." });
        }
        if (!isUnconfirmed(error)) return fail({ text: failureText(error) });
        const what = "os cadastros foram unidos";
        fail({
          text: bothThere
            ? `Não deu para confirmar se ${what}. No momento, os dois ainda existem. Confira o resultado antes de repetir.`
            : maybeDone(error, what, "confira em Clientes antes de repetir"),
        });
        // Also the comparison: another try needs the versions of now.
        void queryClient.invalidateQueries({ queryKey: ["customers"] });
      },
    );
  }

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!choice || pending || query.isFetching) return;
        const { submitter } = event.nativeEvent as SubmitEvent;
        landingRef.current = submitter;
        setAsked(choice);
        setAsking(true);
      }}
    >
      <StepTitle>Qual cadastro fica?</StepTitle>
      {failure && (
        <div
          key={failure.text}
          ref={(node) => {
            if (!node || landingRef.current) return;
            landingRef.current = node;
            focusOnMount(node);
          }}
          tabIndex={-1}
        >
          <FormAlert>
            <p>{failure.text}</p>
            {failure.deal && <DealTabLink deal={failure.deal} />}
          </FormAlert>
        </div>
      )}
      {choice && current && other ? (
        <>
          <RadioField
            legend="Cadastro que fica"
            value={choice.kept.contact.id}
            disabled={pending}
            onValueChange={(id) => {
              onKeep(id);
              setChanges(changes + 1);
            }}
            options={[option(current, "Cadastro atual"), option(other, "Outro cadastro")]}
          />
          <section aria-label="Resultado" className="space-y-3 text-sm">
            <p className="wrap-anywhere">
              <Verdict {...choice} /> será descartado.
            </p>
            <Result rows={mergeRows(choice.kept.contact, choice.discarded.contact, query.data?.different)} />
            <p>Negócios, {readsProperties && "imóveis, "}linha do tempo, follow-ups, arquivos e etiquetas dos dois ficam juntos.</p>
            {choice.kept.contact.has_referrals && <p>{referralsText}</p>}
            {matchesCustomers && <p>{joinsSearches}</p>}
            {lost && (
              <p className="wrap-anywhere">
                <strong className="font-semibold">{lost.who}</strong> {lost.keeps}
              </p>
            )}
          </section>
        </>
      ) : query.isError ? (
        <ErrorState
          description="Não foi possível comparar os cadastros."
          retrying={query.isFetching}
          onRetry={() => void query.refetch()}
        />
      ) : (
        <LoadingRows rows={6} />
      )}
      <p role="status" className="sr-only">
        {changes > 0 && <span key={changes}>Resultado atualizado.</span>}
      </p>
      {back}
      {choice && (
        <FormSheetFooter dirty={false} pending={pending} pendingLabel="Unindo…">
          Unir cadastros
        </FormSheetFooter>
      )}
      <AlertDialog open={asking} onOpenChange={setAsking}>
        <AlertDialogContent
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            landingRef.current?.focus();
          }}
        >
          {asked && (
            <>
              <AlertDialogHeader>
                <AlertDialogTitle className="wrap-anywhere">
                  {asked.kept.contact.name === asked.discarded.contact.name
                    ? "Unir os dois cadastros?"
                    : `Unir ${asked.kept.contact.name} e ${asked.discarded.contact.name}?`}
                </AlertDialogTitle>
                <AlertDialogDescription className="wrap-anywhere">
                  <Verdict {...asked} detailed /> deixa de existir como cadastro separado.{" "}
                  {[
                    lostAccess(asked, members.data)?.who,
                    asked.kept.contact.has_referrals && referralsText,
                    matchesCustomers && joinsSearches,
                    "Não dá para desfazer.",
                  ]
                    .filter(Boolean)
                    .join(" ")}
                </AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel className="h-11 md:h-9">Cancelar</AlertDialogCancel>
                <AlertDialogAction
                  variant="destructive"
                  className="h-11 md:h-9"
                  onClick={() => {
                    // Still on the screen while it leaves.
                    if (asking) merge(asked.kept.contact, asked.discarded.contact);
                  }}
                >
                  Unir cadastros
                </AlertDialogAction>
              </AlertDialogFooter>
            </>
          )}
        </AlertDialogContent>
      </AlertDialog>
    </form>
  );
}

type Members = ReturnType<typeof useAllMembers>["data"];

// Only an agency answers `origin`. The record that stays keeps its own person in charge, if it has one.
function lostAccess({ kept, discarded }: Choice, members: Members) {
  const stays = kept.contact.origin;
  const loser = discarded.contact.origin?.assignee_id;
  if (!stays?.assignee_id) return undefined;
  const keeps = "ontinua vendo os negócios de que cuida, mas perde os follow-ups sem negócio, que ficam sem responsável.";
  if (!members) {
    if (!loser || loser === stays.assignee_id || loser === stays.owner_id) return undefined;
    return {
      who: "A pessoa responsável pelo cadastro descartado pode deixar de ver este cliente.",
      keeps: `Nesse caso, c${keeps}`,
    };
  }
  const member = whoLosesAccess({ owner_id: stays.owner_id, before: loser, after: stays.assignee_id }, members);
  if (!member) return undefined;
  return { who: `${member.name}, responsável pelo cadastro descartado, deixa de ver este cliente.`, keeps: `C${keeps}` };
}

function Verdict({ kept, discarded, keepsCurrent, detailed = false }: Choice & { detailed?: boolean }) {
  const identity = ({ contact, deals }: Compared) => (
    <>
      <strong className="font-semibold">{contact.name}</strong>,{" "}
      <span className="whitespace-nowrap large-text:whitespace-normal">{formatInternationalPhone(contact.whatsapp)}</span>
      {detailed && [contact.email, countDeals(deals)].filter(Boolean).map((detail) => `, ${detail}`)}
    </>
  );
  return (
    <>
      Fica {keepsCurrent ? "o cadastro atual" : "o outro cadastro"}, de {identity(kept)}.{" "}
      {keepsCurrent ? "O outro cadastro" : "O cadastro atual"}, de {identity(discarded)},
    </>
  );
}

function option({ contact, deals }: Compared, origin: string) {
  const description = [
    origin,
    formatInternationalPhone(contact.whatsapp),
    contact.email,
    `Primeiro contato em ${formatDay(contact.first_contact_on)}`,
    countDeals(deals),
  ];
  return { value: contact.id, label: contact.name, description: description.filter(Boolean).join(" · ") };
}

function Result({ rows }: { rows: MergeRow[] }) {
  const wide = useMediaQuery("(min-width: 768px)");
  if (!wide) {
    return (
      <ul className="divide-y rounded-md border px-3">
        {rows.map(({ label, value, outcome, isLost }) => (
          <li key={label} className="space-y-1 py-3">
            <p className="font-semibold">{label}</p>
            <p className="whitespace-pre-wrap wrap-anywhere tabular-nums">{value}</p>
            <p className={cn("whitespace-pre-wrap wrap-anywhere", !isLost && "text-muted-foreground")}>{outcome}</p>
          </li>
        ))}
      </ul>
    );
  }
  return (
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">Dado</TableHead>
          <TableHead scope="col">Resultado</TableHead>
          <TableHead scope="col">O que acontece</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map(({ label, value, outcome, isLost }) => (
          <TableRow key={label}>
            <TableHead scope="row" className="h-auto py-2 align-top whitespace-normal">
              {label}
            </TableHead>
            <TableCell className="align-top whitespace-pre-wrap wrap-anywhere tabular-nums">{value}</TableCell>
            <TableCell className={cn("align-top whitespace-pre-wrap wrap-anywhere", !isLost && "text-muted-foreground")}>
              {outcome}
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}
