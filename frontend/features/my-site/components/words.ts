import { CircleCheck, CircleOff, Clock, ListTodo, TriangleAlert, type LucideIcon } from "lucide-react";
import { formatDay } from "@/components/shared/dates";
import type { Status } from "@/components/shared/status-badge";
import type { Listing, MySite } from "../api/use-my-site";

type Accent = MySite["accent"];
type Hold = Listing["holds"][number] | Listing["purposes"][number]["holds"][number];

export const accents: Record<Accent, { name: string; color: string }> = {
  black: { name: "Preto", color: "oklch(0.17 0 0)" },
  gray: { name: "Cinza", color: "var(--label-gray)" },
  red: { name: "Vermelho", color: "var(--label-red)" },
  orange: { name: "Laranja", color: "var(--label-orange)" },
  mustard: { name: "Mostarda", color: "var(--label-mustard)" },
  green: { name: "Verde", color: "var(--label-green)" },
  blue: { name: "Azul", color: "var(--label-blue)" },
  purple: { name: "Roxo", color: "var(--label-purple)" },
  pink: { name: "Rosa", color: "var(--label-pink)" },
};

export const photoLate = "Quem já abriu o site pode ver a foto por até 1 hora.";
export const counted = (count: number, one: string, many: string) => `${count} ${count === 1 ? one : many}`;

export function purposesText({ listings: { shown_for_rent: rent, shown_for_sale: sale } }: MySite) {
  return [sale > 0 && `${sale} à venda`, rent > 0 && `${rent} para alugar`].filter(Boolean).join(" · ");
}

export type Reason = {
  label: string;
  text: string;
  icon: LucideIcon;
  tone: Status["tone"];
  // Without a place in the record, it is solved by checking the texts.
  way?: { label: string; hash: string };
};

// In the order in which they are told.
const order: Hold[] = [
  "sold",
  "rented",
  "off_market",
  "no_authorization",
  "authorization_for_other_purpose",
  "authorization_not_started",
  "authorization_over",
  "authorization_without_file",
  "no_price",
  "no_photo",
  "not_checked",
];

const inPurpose = { sale: "Venda", rent: "Aluguel" };
const authorization = { label: "Ver autorização", hash: "#autorizacao" };
const property = { label: "Abrir imóvel", hash: "" };

function reasonOf(hold: Hold, purpose?: Listing["purposes"][number]): Reason {
  const off = { icon: CircleOff, tone: "muted" } as const;
  const warning = { icon: TriangleAlert, tone: "warning" } as const;
  const day = purpose?.authorization_ends_on;
  const sells = purpose?.purpose === "sale";
  switch (hold) {
    case "sold":
      return { label: "vendido", text: "O imóvel está como vendido.", way: property, ...off };
    case "rented":
      return { label: "alugado", text: "O imóvel está como alugado.", way: property, ...off };
    case "off_market":
      return { label: "fora do mercado", text: "O imóvel está fora do mercado.", way: property, ...off };
    case "no_authorization":
      return { label: "sem autorização", text: "Falta a autorização para anunciar.", way: authorization, ...warning };
    case "authorization_for_other_purpose": {
      const text = `A autorização é só para ${sells ? "aluguel" : "venda"}.`;
      return { label: "sem autorização", text, way: authorization, ...warning };
    }
    case "authorization_not_started":
      return { label: "sem autorização", text: "A autorização ainda não começou.", way: authorization, ...warning };
    case "authorization_over": {
      const text = day ? `A autorização venceu em ${formatDay(day)}.` : "A autorização acabou.";
      return { label: "sem autorização", text, way: authorization, ...warning };
    }
    case "authorization_without_file": {
      const way = { ...authorization, label: "Enviar arquivo" };
      return { label: "falta o arquivo assinado", text: "Falta o arquivo assinado da autorização.", way, ...warning };
    }
    case "no_price": {
      const text = sells ? "Falta o preço de venda." : "Falta o valor do aluguel.";
      return { label: "sem preço", text, way: { label: "Informar preço", hash: "#precos" }, ...warning };
    }
    case "no_photo": {
      const text = "Falta uma foto escolhida para o site.";
      return { label: "sem foto", text, way: { label: "Ver fotos do imóvel", hash: "#fotos" }, ...warning };
    }
    case "not_checked":
      return { label: "falta conferir", text: "Falta conferir os textos e as fotos.", icon: ListTodo, tone: "warning" };
  }
}

export function reasonsOf({ holds, purposes }: Pick<Listing, "holds" | "purposes">): Reason[] {
  const found = [
    ...holds.map((hold) => ({ hold, purpose: undefined })),
    ...purposes.flatMap((purpose) => purpose.holds.map((hold) => ({ hold, purpose }))),
  ].toSorted((a, b) => order.indexOf(a.hold) - order.indexOf(b.hold));
  const reasons = new Map<string, Reason>();
  for (const { hold, purpose } of found) {
    const reason = reasonOf(hold, purpose);
    // The same for the sale and for the rent is told once. Else each says of which it is.
    const isShared = !purpose || purposes.length === 1 || purposes.every(({ holds: all, authorization_ends_on: day }) =>
      all.includes(hold) && hold !== "authorization_for_other_purpose" && hold !== "no_price" && day === purpose.authorization_ends_on);
    const text = isShared ? reason.text : `${inPurpose[purpose.purpose]} fora: ${lower(reason.text)}`;
    if (!reasons.has(text)) reasons.set(text, { ...reason, text });
  }
  return [...reasons.values()];
}

const lower = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

// Where it is: shown by `is_shown`, which the server decides by the same rule of the site.
export function statusOf(listing: Listing): Status {
  const { is_reserved, is_shown, purposes } = listing;
  if (is_shown) {
    if (is_reserved) return { label: "Reservado, no site", icon: Clock, tone: "muted" };
    const open = purposes.filter(({ holds }) => holds.length === 0);
    const only = open.length < purposes.length && open[0] && ` só para ${open[0].purpose === "sale" ? "venda" : "aluguel"}`;
    return { label: `No site${only || ""}`, icon: CircleCheck, tone: "success" };
  }
  const [reason] = reasonsOf(listing);
  if (!reason) return { label: "Fora do site", icon: CircleOff, tone: "muted" };
  const { icon, label, tone } = reason;
  if (!reason.way) return { label: "Falta conferir", icon, tone };
  return { label: label === "fora do mercado" ? "Fora do mercado" : `Fora: ${label}`, icon, tone };
}

// Of what is on the site and leaves it in the next 7 days, today included.
export function endingSoon({ is_shown, purposes }: Listing, today: string, lastDay: string) {
  if (!is_shown) return [];
  const ending = purposes.filter(
    ({ authorization_ends_on: day, holds }) => holds.length === 0 && day && day >= today && day <= lastDay,
  );
  const open = purposes.filter(({ holds }) => holds.length === 0);
  const text = (who: string, day: string) => `${who} do site em ${formatDay(day)}, quando a autorização vence.`;
  const days = new Set(ending.map(({ authorization_ends_on: day }) => day));
  const [day] = days;
  if (ending.length === open.length && days.size === 1 && day) return [text("Sai", day)];
  return ending.map(({ authorization_ends_on, purpose }) =>
    text(purpose === "sale" ? "A venda sai" : "O aluguel sai", authorization_ends_on ?? ""),
  );
}
