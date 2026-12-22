import Link from "next/link";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import type { Birthday } from "../api/use-agenda";

export function BirthdayItem({ birthday: { id, name, whatsapp, turns, birth_date, birthday_on } }: { birthday: Birthday }) {
  const bornOnLeapDay = birth_date.endsWith("-02-29") && !birthday_on.endsWith("-02-29");
  return (
    <li className="space-y-1 py-3 text-sm">
      <Link href={`/clientes/${id}`} className="text-base text-primary underline wrap-anywhere md:text-sm">
        {name}
      </Link>
      <p className="flex flex-wrap gap-x-3 text-muted-foreground tabular-nums">
        <span>{formatInternationalPhone(whatsapp)}</span>
        <span>
          faz {turns} {turns === 1 ? "ano" : "anos"}
        </span>
        {bornOnLeapDay && <span>nasceu em 29/02</span>}
      </p>
    </li>
  );
}
