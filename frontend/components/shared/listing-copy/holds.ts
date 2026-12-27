import { CircleCheck, CircleOff, Clock, ListTodo, TriangleAlert } from "lucide-react";
import type { Status } from "@/components/shared/status-badge";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];
export type DeskRow = Schemas["CatalogueDeskRowDto"];
export type DeskDraft = Schemas["CatalogueDeskDto"];
type Hold = Schemas["CatalogueHoldDto"];

// Where each reason is solved: in the record of the property, in the sheet, or with our team.
type Way = { label: string; hash: string } | "check" | "confirm" | "restore" | "support";
type HoldWords = Status & { reason: string; way: Way };

const off = { icon: CircleOff, tone: "muted" } as const;
const warning = { icon: TriangleAlert, tone: "warning" } as const;
const record = { label: "Abrir imóvel", hash: "" };

export const holdWords: Record<Hold, HoldWords> = {
  restored: { label: "Fora: confirme para voltar", reason: "confirme para voltar", way: "restore", ...warning },
  sold: { label: "Fora: vendido", reason: "vendido", way: record, ...off },
  rented: { label: "Fora: alugado", reason: "alugado", way: record, ...off },
  off_market: { label: "Fora do mercado", reason: "fora do mercado", way: record, ...off },
  no_authorization: {
    label: "Fora: sem autorização de venda",
    reason: "sem autorização de venda",
    way: { label: "Ver autorização", hash: "#autorizacao" },
    ...warning,
  },
  authorization_without_file: {
    label: "Fora: falta o arquivo assinado",
    reason: "falta o arquivo assinado",
    way: { label: "Enviar arquivo", hash: "#autorizacao" },
    ...warning,
  },
  partners_not_confirmed: { label: "Fora: confirme a autorização", reason: "confirme a autorização", way: "confirm", ...warning },
  no_price: {
    label: "Fora: sem preço de venda",
    reason: "sem preço de venda",
    way: { label: "Informar preço", hash: "#precos" },
    ...warning,
  },
  no_photo: { label: "Fora: sem foto", reason: "sem foto", way: { label: "Ver fotos do imóvel", hash: "#fotos" }, ...warning },
  not_checked: { label: "Falta conferir", reason: "falta conferir os textos e as fotos", way: "check", icon: ListTodo, tone: "warning" },
  held: { label: "Fora: em análise pelo Imobflix", reason: "em análise pelo Imobflix", way: "support", ...warning },
};

export function statusOf({ audience, holds, is_reserved, is_shown }: DeskRow): Status {
  if (!audience) return { label: "Não está no catálogo", ...off };
  if (is_shown && is_reserved) return { label: "Reservado, no catálogo", icon: Clock, tone: "muted" };
  if (is_shown) return { label: "No catálogo", icon: CircleCheck, tone: "success" };
  const [first] = holds;
  return first ? holdWords[first] : { label: "Fora do catálogo", ...off };
}

export const brokersText = (count: number) => (count === 1 ? "1 corretor" : `${count} corretores`);
export const audienceText = ({ audience, reader_count }: DeskRow) =>
  audience === "chosen" ? brokersText(reader_count) : "Todos os corretores";

// What the sheet itself does not solve. A copy without a photo is solved there when the property has one that is ready.
export function blockOf({ holds, photos }: DeskDraft) {
  const hasPhoto = photos.some(({ images }) => images.length > 0);
  const inSheet: Hold[] = ["restored", "partners_not_confirmed", "not_checked", ...(hasPhoto ? (["no_photo"] as const) : [])];
  const hold = holds.find((each) => !inSheet.includes(each));
  return hold && holdWords[hold];
}

// Without a price or a ready photo there is no page to open.
export const hasPage = ({ holds, offer_id }: DeskRow) =>
  Boolean(offer_id) && !holds.includes("no_price") && !holds.includes("no_photo");
