"use client";

import { useId, useState } from "react";
import { ChevronDown } from "lucide-react";
import { formatDateTime } from "@/components/shared/date-time";
import { focusNext } from "@/components/shared/focus-next";
import { Fold } from "@/components/shared/fold";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { shownElement } from "@/components/shared/shown-element";
import { StatusBadge } from "@/components/shared/status-badge";
import { Value, Values } from "@/components/shared/values";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCurrentUser } from "@/lib/session";
import type { MonthAction, MonthChange, MonthDetail, MonthRecord, MonthSummary } from "../schemas/month";
import { ConfirmedRemoval, ConfirmedWrite, useReportedWrite, WriteButton } from "./confirmed-write";
import {
  calculatedAgain,
  contractTexts,
  dueText,
  isRecord,
  missingTexts,
  owed,
  monthChangeText,
  monthText,
  monthTitle,
  reais,
  recordAmount,
  recordNoun,
  statusOf,
} from "./month-texts";

type Heading = React.RefObject<HTMLElement | null>;
export type SheetAction = Exclude<MonthAction, "dismissal" | "undoDismissal" | "useContract" | "removeRecord">;

export type MonthWrites = {
  useContract: (month: MonthDetail) => Promise<unknown>;
  dismiss: (month: MonthDetail) => Promise<unknown>;
  undoDismissal: (month: MonthDetail) => Promise<unknown>;
  remove: (month: MonthDetail, record: MonthRecord) => Promise<unknown>;
};

type Row = Pick<MonthSummary, "month" | "rentalId">;
const rowId = ({ month, rentalId }: Row) => `mes-${rentalId}-${month}`;
export const monthRow = (row: Row) => shownElement(`#${rowId(row)}`);

// The content of the open month comes after its button, in a region named by it.
export function MonthRow({
  month,
  isOpen,
  onToggle,
  children,
}: {
  month: MonthSummary;
  isOpen: boolean;
  onToggle: () => void;
  children: React.ReactNode;
}) {
  const id = useId();
  return (
    <li tabIndex={-1} className="py-1">
      <button
        type="button"
        id={rowId(month)}
        aria-expanded={isOpen}
        aria-controls={isOpen ? id : undefined}
        onClick={onToggle}
        className="flex min-h-11 w-full items-start gap-2 rounded-md py-2 text-left text-sm outline-offset-2 focus-visible:outline-2 focus-visible:outline-ring"
      >
        <span className="min-w-0 flex-1 space-y-1 tabular-nums">
          <MonthLines month={month} />
        </span>
        <ChevronDown className={isOpen ? "mt-0.5 size-4 shrink-0 rotate-180" : "mt-0.5 size-4 shrink-0"} aria-hidden />
      </button>
      {isOpen && (
        <div id={id} role="region" aria-label={monthTitle(month.month)} className="space-y-4 pt-2 pb-4">
          {children}
        </div>
      )}
    </li>
  );
}

// Also the row of "Aluguéis do mês". Only spans: it goes inside a button and inside a link.
export function MonthLines({ month }: { month: MonthSummary }) {
  return (
    <>
      <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span className="font-semibold">{monthTitle(month.month)}</span> <StatusBadge status={statusOf(month)} />
      </span>{" "}
      <span className="block">{dueText(month)}</span>{" "}
      {missingTexts(month).map((text) => (
        <span key={text} className="block">
          {text}{" "}
        </span>
      ))}
    </>
  );
}

const sheetLabels: Record<Exclude<SheetAction, "receipt">, string> = {
  transfer: "Registrar repasse",
  deduction: "Registrar desconto",
  return: "Registrar devolução",
  fee: "Registrar taxa",
  amounts: "Mudar valores do mês",
};

// The others are said beside what they change.
const order: Exclude<MonthAction, "useContract" | "removeRecord">[] = ["receipt", "transfer", "fee", "return", "deduction", "amounts", "dismissal", "undoDismissal"];

// The next thing to do, and none when all is done.
function nextAction(month: MonthDetail) {
  const { actions, byContract, feeToReceive, isToCheck, missing, total, toTransfer } = month;
  // What was paid covers the contract: another receipt or a transfer now would be of an amount that nobody owes.
  if (isToCheck && byContract && total - missing >= byContract.total && actions.includes("useContract")) return "useContract";
  if (missing > 0 && actions.includes("receipt")) return "receipt";
  if (toTransfer > 0 && actions.includes("transfer")) return "transfer";
  if (feeToReceive > 0 && actions.includes("fee")) return "fee";
}

const maxButtons = 3;

// A deduction may advance too, with no transfer to remove, and who left the rental could not be chosen again.
const canRedoTransfer = ({ actions, advanced, landlords, transferred }: MonthDetail) =>
  advanced > 0 &&
  transferred > 0 &&
  actions.includes("removeRecord") &&
  actions.includes("transfer") &&
  landlords.every(({ isLandlord, transferred }) => isLandlord || transferred === 0);

export function MonthDetails({
  month,
  writes,
  headingRef,
  onOpen,
}: {
  month: MonthDetail;
  writes: MonthWrites;
  headingRef: Heading;
  onOpen: (action: SheetAction, opener: HTMLElement) => void;
}) {
  const [showsMore, setShowsMore] = useState(false);
  const moreId = useId();
  const next = nextAction(month);
  // Of a paid month, only a penalty may still come in: never among the first ones.
  const last = month.missing === 0 ? "receipt" : undefined;
  const actions = order
    .filter((action) => month.actions.includes(action))
    .sort((a, b) => Number(b === next) - Number(a === next) || Number(a === last) - Number(b === last));
  const count = last && actions.includes("receipt") ? Math.min(maxButtons, actions.length - 1) : maxButtons;
  const draw = (action: (typeof order)[number]) => (
    <ActionButton
      key={action}
      action={action}
      month={month}
      writes={writes}
      headingRef={headingRef}
      isNext={action === next}
      onOpen={onOpen}
    />
  );
  return (
    <>
      <MonthAmountsList month={month} />
      {canRedoTransfer(month) && (
        <p className="text-sm">Se o proprietário devolver, remova o repasse. Se uma parte ficou com ele, registre de novo só essa parte.</p>
      )}
      <ContractChanged month={month} writes={writes} headingRef={headingRef} />
      {actions.length > 0 && (
        <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
          {actions.slice(0, count).map(draw)}
          {actions.length > count && (
            <Button
              variant="outline"
              className="h-11 md:h-9"
              aria-expanded={showsMore}
              aria-controls={showsMore ? moreId : undefined}
              onClick={() => setShowsMore(!showsMore)}
            >
              Mais ações <span className="sr-only">de {monthText(month.month)}</span>
            </Button>
          )}
        </div>
      )}
      {showsMore && actions.length > count && (
        <div id={moreId} className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
          {actions.slice(count).map(draw)}
        </div>
      )}
      <LateTenants month={month} />
      <HowItWasMade month={month} />
    </>
  );
}

// An initial alone, as in "J. Modelo", is not a name to call somebody by.
function greeting(type: "person" | "company", name: string) {
  const first = name.trim().split(/\s+/)[0]!;
  const isName = type === "person" && (first.match(/\p{L}/gu)?.length ?? 0) > 1;
  return isName ? `Olá, ${first}!` : "Olá!";
}

// Asks, and never says that the rent is late nor how much it is: somebody else may read it. It also has to be true for
// who paid only a part.
function LateTenants({ month: { lateTenants, month } }: { month: MonthDetail }) {
  const noticeId = useId();
  const broker = useCurrentUser().data?.name;
  if (!broker || lateTenants.length === 0) return null;
  const rest = `Aqui é ${broker}. Podemos conferir o pagamento do aluguel de ${monthText(month)}? Se já pagou, me mande o comprovante, por favor.`;
  return (
    <div className="space-y-3 text-sm">
      <ul className="space-y-3">
        {lateTenants.map(({ id, type, name, phone }) => (
          <li key={id} className="flex flex-wrap items-center gap-x-4 gap-y-2">
            <p className="min-w-0 wrap-anywhere">
              {name} <span className="block text-muted-foreground tabular-nums">{formatInternationalPhone(phone)}</span>
            </p>
            <WhatsappLink
              phone={phone}
              name={name}
              text={`${greeting(type, name)} ${rest}`}
              aria-describedby={noticeId}
              variant="outline"
              className="h-11 md:h-9"
            />
          </li>
        ))}
      </ul>
      <p id={noticeId} className="text-muted-foreground">
        A conversa abre com o texto pronto: leia antes de enviar. Evite mandar à noite, aos domingos e em feriados.
      </p>
    </div>
  );
}

function ActionButton({
  action,
  month,
  writes,
  headingRef,
  isNext,
  onOpen,
}: {
  action: (typeof order)[number];
  month: MonthDetail;
  writes: MonthWrites;
  headingRef: Heading;
  isNext: boolean;
  onOpen: (action: SheetAction, opener: HTMLElement) => void;
}) {
  const { isPending, run } = useReportedWrite(`${rowId(month)}-undo-dismissal`);
  const name = monthText(month.month);
  if (action === "dismissal") {
    return (
      <ConfirmedWrite
        recordId={rowId(month)}
        label="Dispensar o mês"
        about={`de ${name}`}
        pendingLabel="Salvando…"
        title={`Dispensar o aluguel de ${name}?`}
        description="O inquilino não deve nada neste mês, e ele sai dos avisos. Você pode desfazer."
        confirmLabel="Dispensar"
        destructive={false}
        write={() => writes.dismiss(month)}
        notice="Mês dispensado."
        landing={() => monthRow(month)}
        headingRef={headingRef}
      />
    );
  }
  if (action === "undoDismissal") {
    return (
      <WriteButton
        isPending={isPending}
        onClick={async ({ currentTarget }) => {
          if (await run(() => writes.undoDismissal(month), "O mês voltou a valer.")) {
            focusNext(currentTarget, monthRow(month));
          }
        }}
      >
        {isPending ? "Salvando…" : "Desfazer dispensa"} <span className="sr-only">de {name}</span>
      </WriteButton>
    );
  }
  const label =
    action !== "receipt" ? sheetLabels[action] : month.way === "direct" ? "Registrar pagamento" : "Registrar recebimento";
  return (
    <Button
      variant={isNext ? "default" : "outline"}
      className="h-11 md:h-9"
      onClick={(event) => onOpen(action, event.currentTarget)}
    >
      {label} <span className="sr-only">de {name}</span>
    </Button>
  );
}

function ContractChanged({ month, writes, headingRef }: { month: MonthDetail; writes: MonthWrites; headingRef: Heading }) {
  const texts = contractTexts(month);
  const { byContract, total } = month;
  if (!byContract || texts.length === 0) return null;
  const isSameTotal = byContract.total === total;
  const question = isSameTotal
    ? "Usar os valores do contrato neste mês?"
    : byContract.total === 0
      ? "Deixar este mês sem aluguel?"
      : `Usar ${reais(byContract.total)} neste mês?`;
  return (
    <Alert>
      <AlertDescription className="space-y-2 text-foreground">
        {texts.map((text) => (
          <p key={text}>{text}</p>
        ))}
        {month.actions.includes("useContract") && (
          <ConfirmedWrite
            recordId={rowId(month)}
            label="Usar este valor"
            isNext={nextAction(month) === "useContract"}
            about={`em ${monthText(month.month)}`}
            pendingLabel="Salvando…"
            title={question}
            description={`${isSameTotal ? `${texts.join(" ")} ` : ""}${calculatedAgain(month.way)} O que você já registrou continua.`}
            confirmLabel="Usar este valor"
            destructive={false}
            write={() => writes.useContract(month)}
            notice="Valor do mês alterado."
            landing={() => monthRow(month)}
            headingRef={headingRef}
          />
        )}
      </AlertDescription>
    </Alert>
  );
}

type AmountRow = [label: string, value: React.ReactNode];

// Only what there is to say: a zero says nothing, but in what the month is worth.
const some = (cents: number) => (cents > 0 ? reais(cents) : undefined);

function Amounts({ rows }: { rows: AmountRow[] }) {
  return (
    <Values>
      {rows.map(
        ([label, value]) =>
          value && (
            <Value key={label} label={label}>
              {value}
            </Value>
          ),
      )}
    </Values>
  );
}

// What explains the amounts on sight. What is still to come in, to pass on or to give back is never here.
function HowItWasMade({ month }: { month: MonthDetail }) {
  const [isOpen, setIsOpen] = useState(false);
  const { amounts, parts, way } = month;
  const rows: AmountRow[] = [
    [
      "Aluguel",
      <>
        {reais(amounts.rent)}
        {parts.map(({ days, daysOfMonth, rent }, index) => (
          <span key={index} className="block text-muted-foreground">
            {days} de {daysOfMonth} dias de {reais(rent)}
          </span>
        ))}
      </>,
    ],
    ["Condomínio", amounts.condominium !== null && reais(amounts.condominium)],
    ["IPTU", amounts.propertyTax !== null && reais(amounts.propertyTax)],
    [
      "Taxa de administração",
      month.situation !== "dismissed" && (
        <>
          {reais(amounts.fee)}
          {way !== "direct" && month.missing > 0 && month.earnedFee > 0 && (
            <span className="block text-muted-foreground">Já descontada: {reais(month.earnedFee)}</span>
          )}
        </>
      ),
    ],
    ["Descontos do repasse", way !== "direct" && some(month.deducted)],
    ["Devolvido ao inquilino", some(month.returned)],
  ];
  const shown = rows.filter(([, value]) => value);
  return (
    <Fold
      title="De onde vêm os valores"
      about={`em ${monthText(month.month)}`}
      summary={shown.map(([label]) => label).join(" · ")}
      isOpen={isOpen}
      onToggle={() => setIsOpen(!isOpen)}
    >
      <Amounts rows={shown} />
    </Fold>
  );
}

function MonthAmountsList({ month }: { month: MonthDetail }) {
  const { isToCheck, situation, way } = month;
  const missing = owed(month);
  const isDirect = way === "direct";
  const rows: AmountRow[] = [
    ["Valor do mês", reais(month.total)],
    ["Vencimento", formatDay(month.dueOn)],
    [isDirect ? "Pago ao proprietário" : "Recebido", some(month.received)],
    [
      isDirect ? "Falta pagar" : "Falta receber",
      missing > 0 && (
        <>
          {reais(missing)}
          {isToCheck && <span className="block text-muted-foreground">Pelo contrato</span>}
        </>
      ),
    ],
    ["Multa e juros", some(month.lateCharges)],
    ...(isDirect
      ? ([
          ["Taxa recebida", some(month.receivedFee)],
          ["Taxa a receber", some(month.feeToReceive)],
        ] satisfies AmountRow[])
      : ([
          [
            "Repassado",
            month.transferred > 0 && (
              <>
                {reais(month.transferred)}
                {month.landlords.map(
                  ({ id, isLandlord, name, transferred }) =>
                    !isLandlord && (
                      <span key={id} className="block text-muted-foreground">
                        {reais(transferred)} para {name}, que saiu da locação
                      </span>
                    ),
                )}
              </>
            ),
          ],
          [
            "A repassar",
            month.toTransfer > 0 && (
              <>
                {reais(month.toTransfer)}
                {month.transferOn && <span className="block">até {formatDay(month.transferOn)}</span>}
              </>
            ),
          ],
        ] satisfies AmountRow[])),
    ["Pago a mais", some(month.paidInExcess)],
  ];
  return (
    <>
      <Amounts rows={rows} />
      {isDirect && situation === "late" && <p className="text-sm">Confirme com o proprietário se o aluguel foi pago.</p>}
    </>
  );
}

export function MonthChanges({
  month,
  changes,
  writes,
  headingRef,
  listRef,
}: {
  month: MonthDetail;
  changes: MonthChange[];
  writes: MonthWrites;
  headingRef: Heading;
  listRef?: React.Ref<HTMLOListElement>;
}) {
  if (changes.length === 0) return null;
  return (
    <div className="space-y-2">
      <h5 className="text-sm font-semibold">Registros do mês</h5>
      <ol ref={listRef} className="divide-y">
        {changes.map((change) => (
          <li key={change.id} tabIndex={-1} className="space-y-1 py-3 text-sm wrap-anywhere tabular-nums first:pt-0 last:pb-0">
            <p>
              {isRecord(change) && change.isRemoved ? (
                <>
                  <span className="font-semibold">Removido</span> <s>{monthChangeText(change, month.way)}</s>
                </>
              ) : (
                monthChangeText(change, month.way)
              )}
            </p>
            <p className="text-muted-foreground">
              por {change.author ?? "autor não disponível"},{" "}
              <time dateTime={change.at}>{formatDateTime(change.at)}</time>
            </p>
            {month.actions.includes("removeRecord") && isRecord(change) && !change.isRemoved && (
              <RemoveRecord month={month} record={change} writes={writes} headingRef={headingRef} />
            )}
          </li>
        ))}
      </ol>
    </div>
  );
}

function RemoveRecord({
  month,
  record,
  writes,
  headingRef,
}: {
  month: MonthDetail;
  record: MonthRecord;
  writes: MonthWrites;
  headingRef: Heading;
}) {
  const seesFinances = useCurrentUser().data?.workspace?.permissions.includes("finance:access");
  const noun = recordNoun(record.kind, month.way);
  // Entered there by hand: nothing here takes it away. The brokerage may be there as a commission, which is another matter.
  const mayHaveFee = record.kind === "receipt" ? month.amounts.fee > 0 : record.kind === "fee" && record.reason === "administration";
  const what = `${recordAmount(record)}, de ${formatDay(record.on)}`;
  return (
    <ConfirmedRemoval
      recordId={record.id}
      label="Remover"
      about={`${noun}, ${what}`}
      title={`Remover ${noun}?`}
      description={`${what}. O histórico mostra que foi removido. Isso não mexe no dinheiro.${record.kind === "receipt" ? ` ${calculatedAgain(month.way)}` : ""}${seesFinances && mayHaveFee ? " Se você já lançou a taxa no Financeiro, confira lá também." : ""}`}
      pendingLabel="Removendo…"
      write={() => writes.remove(month, record)}
      notice="Registro removido."
      landing={(button) => button.closest("li")}
      headingRef={headingRef}
    />
  );
}
