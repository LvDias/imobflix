"use client";

import { Info } from "lucide-react";
import { useSyncExternalStore } from "react";
import { flushSync } from "react-dom";
import { businessDate, formatDay } from "@/components/shared/business-date";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";
import { useSignature } from "@/features/profile/components/use-signature";
import type { Development, FloorPlan } from "@/features/properties/developments/api/use-developments";
import { hasPricesInForce } from "@/features/properties/developments/prices-in-force";
import { textToSend } from "@/features/properties/developments/text-to-send";

const label = "Enviar no WhatsApp";
const look = { variant: "outline", className: "h-11 md:h-9" } as const;

// The page may stay open while the day changes: with one timer for all the buttons, they look at the day again when it turns.
// The timer alone is not enough: a page out of sight is late with it, so a touch and the return to the page also look.
const readers = new Set<() => void>();
const readAll = () => readers.forEach((read) => read());
let timer: ReturnType<typeof setTimeout> | undefined;
function waitForTurn() {
  const untilTurn = Date.parse(`${businessDate(1)}T00:00:00-03:00`) - Date.now();
  // Never one long wait: the time that a computer sleeps does not count in it.
  timer = setTimeout(() => {
    waitForTurn();
    readAll();
  }, Math.min(untilTurn, 60_000));
}
function subscribe(read: () => void) {
  if (readers.size === 0) waitForTurn();
  readers.add(read);
  document.addEventListener("visibilitychange", read);
  return () => {
    readers.delete(read);
    document.removeEventListener("visibilitychange", read);
    if (readers.size === 0) clearTimeout(timer);
  };
}
const today = () => businessDate();
// At once: the browser opens the address that the link has when the touch ends.
const readDay = () => flushSync(readAll);

function priceNotice(development: Development, day: string) {
  const { next_price_list: next, price_list: list } = development;
  if (!list || hasPricesInForce(development, day)) return undefined;
  if (next && next.starts_on <= day) {
    return `O texto vai sem o preço, porque uma tabela nova começou em ${formatDay(next.starts_on)}. Atualize a página para usar os preços dela.`;
  }
  return (
    list.ends_on &&
    `O texto vai sem o preço, porque a tabela venceu em ${formatDay(list.ends_on)}. Confirme com a construtora antes de enviar.`
  );
}

function useSending(development: Development) {
  const signed = useSignature();
  const day = useSyncExternalStore(subscribe, today, today);
  if (!signed) return undefined;
  const notices = [
    !development.registration_number &&
      "O texto vai sem o registro de incorporação, que falta no cadastro. Confirme com a construtora antes de enviar.",
    priceNotice(development, day),
    ...signed.notices,
  ].filter(Boolean);
  return { signature: signed.signature, day, notices, noticesId: `avisos-do-envio-${development.id}` };
}

export function SendFloorPlan({ development, plan }: { development: Development; plan: FloorPlan }) {
  const sending = useSending(development);
  if (!sending) {
    return (
      <Button type="button" disabled {...look}>
        {label} <span className="sr-only">{plan.name}</span>
      </Button>
    );
  }
  return (
    <WhatsappLink
      label={label}
      name={plan.name}
      text={textToSend(development, plan, sending.signature, sending.day)}
      aria-describedby={sending.notices.length > 0 ? sending.noticesId : undefined}
      onClick={readDay}
      onAuxClick={readDay}
      onContextMenu={readDay}
      {...look}
    />
  );
}

// Once for all the floor plans: nothing here changes from one to the other, and there may be 100 of them.
export function SendNotices({ development }: { development: Development }) {
  const sending = useSending(development);
  if (!sending || sending.notices.length === 0) return null;
  return (
    <div className="space-y-1 text-sm">
      <p className="font-medium">Antes de enviar uma planta no WhatsApp</p>
      <ul id={sending.noticesId} className="space-y-1">
        {sending.notices.map((notice, index) => (
          <li key={index} className="flex items-start gap-1.5">
            <Info className="mt-0.5 size-4 shrink-0" aria-hidden />
            <span>{notice}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
