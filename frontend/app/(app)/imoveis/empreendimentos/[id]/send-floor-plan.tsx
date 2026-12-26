"use client";

import { Info } from "lucide-react";
import Link from "next/link";
import { formatDay } from "@/components/shared/dates";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";
import { useProfile, type Profile } from "@/features/profile/api/use-profile";
import { isInactive, profilePath } from "@/features/profile/components/steps";
import type { Development, FloorPlan } from "@/features/properties/developments/api/use-developments";
import { textToSend } from "@/features/properties/developments/text-to-send";
import { useCurrentUser } from "@/lib/session";

const label = "Enviar no WhatsApp";
const look = { variant: "outline", className: "h-11 md:h-9" } as const;

function creciOf({ public: { creci } }: Profile) {
  const { number, state, status, type } = creci;
  return number && state && type !== "intern" && !isInactive(status) ? `CRECI-${state} ${number}` : undefined;
}

function useSending({ id, price_list: list, registration_number }: Development) {
  const { data: user } = useCurrentUser();
  const profile = useProfile();
  if (!user || profile.isPending) return undefined;
  const creci = profile.data && creciOf(profile.data);
  const name = profile.data?.public.professional_name || user.name;
  const notices = [
    !registration_number &&
      "O texto vai sem o registro de incorporação, que falta no cadastro. Confirme com a construtora antes de enviar.",
    list?.state === "expired" &&
      list.ends_on &&
      `O texto vai sem o preço, porque a tabela venceu em ${formatDay(list.ends_on)}. Confirme com a construtora antes de enviar.`,
    !profile.data && "Não foi possível ler o seu CRECI. O texto vai sem ele.",
    profile.data && !creci && (
      <>
        O texto vai sem o seu CRECI, porque não há um ativo no seu perfil.{" "}
        <Link href={`${profilePath}?etapa=creci`} className="underline underline-offset-4">
          Conferir CRECI
        </Link>
      </>
    ),
  ].filter(Boolean);
  return { signature: [name, creci].filter(Boolean).join(", "), notices, noticesId: `avisos-do-envio-${id}` };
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
      text={textToSend(development, plan, sending.signature)}
      aria-describedby={sending.notices.length > 0 ? sending.noticesId : undefined}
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
