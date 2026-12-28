import { TriangleAlert } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Value, Values } from "@/features/customers/shared/components/values";
import type { components } from "@/lib/api/schema";

type Export = components["schemas"]["ContactExportDto"];

const kinds = {
  note: { label: "Observação", one: "a observação", many: "as observações" },
  invalid: { label: "Por que não vale", one: "o motivo de não valer", many: "os motivos de não valer" },
  changed: { label: "Motivo da troca", one: "o motivo da troca", many: "os motivos das trocas" },
  removed: { label: "Motivo da remoção", one: "o motivo da remoção", many: "os motivos das remoções" },
  ofProperty: {
    label: "Motivo da troca ou da remoção",
    one: "o motivo da troca ou da remoção no imóvel",
    many: "os motivos das trocas e das remoções nos imóveis",
  },
};
type Kind = keyof typeof kinds;
export type ReferralText = { kind: Kind; text: string };

const ofHistory: Record<string, Kind | undefined> = { referral_changed: "changed", referral_removed: "removed" };
const inOrder: Kind[] = ["note", "invalid", "changed", "removed", "ofProperty"];

// What was typed about who referred the person or a property of theirs, as it is in the file.
export function referralTexts({
  referral,
  activities,
  property_referrals = [],
}: Pick<Export, "referral" | "activities" | "property_referrals">): ReferralText[] {
  const found: { kind?: Kind; text?: string | null }[] = [
    { kind: "note", text: referral?.note },
    { kind: "invalid", text: referral?.invalid_reason },
    ...activities.map(({ kind, text }) => ({ kind: ofHistory[kind], text })),
    ...property_referrals.flatMap(({ note, invalid_reason, change_reasons }) => [
      { kind: "note" as const, text: note },
      { kind: "invalid" as const, text: invalid_reason },
      ...change_reasons.map((text) => ({ kind: "ofProperty" as const, text })),
    ]),
  ];
  return found.flatMap(({ kind, text }) => (kind && text ? [{ kind, text }] : []));
}

function warning(texts: ReferralText[]) {
  const named = inOrder.flatMap((kind) => {
    const count = texts.filter((text) => text.kind === kind).length;
    return count === 0 ? [] : [count === 1 ? kinds[kind].one : kinds[kind].many];
  });
  const start = `O arquivo não diz quem indicou, mas leva ${new Intl.ListFormat("pt-BR").format(named)}`;
  if (texts.length === 1) {
    const [written, it] = texts[0].kind === "note" ? ["escrita", "ela"] : ["escrito", "ele"];
    return `${start} como foi ${written}. Leia antes de entregar: ${it} pode trazer o nome dessa pessoa.`;
  }
  return `${start} como foram escritos. Leia ${texts.length === 2 ? "os dois" : "todos"} antes de entregar: eles podem trazer o nome dessa pessoa.`;
}

export function ReferralTexts({ texts }: { texts: ReferralText[] }) {
  return (
    <Alert role="note">
      <TriangleAlert className="text-warning!" aria-hidden />
      <AlertDescription className="text-foreground">
        <div className="mb-2">{warning(texts)}</div>
        <Values>
          {texts.map(({ kind, text }, index) => (
            <Value key={index} label={kinds[kind].label} wide>
              {text}
            </Value>
          ))}
        </Values>
      </AlertDescription>
    </Alert>
  );
}
