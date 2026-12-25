"use client";

import { Info } from "lucide-react";
import Link from "next/link";
import { useId } from "react";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";
import { useAuthorizationSituation } from "@/features/customers/properties/api/use-authorizations";
import { useProfile, type Profile } from "@/features/profile/api/use-profile";
import { isInactive, profilePath } from "@/features/profile/components/steps";
import type { Property } from "@/features/properties/shared/api/use-properties";
import { textToSend } from "@/features/properties/shared/text-to-send";
import { useCurrentUser } from "@/lib/session";

const label = "Enviar no WhatsApp";
const look = { variant: "outline", className: "h-11 md:h-9" } as const;
const purposes = { sale: "venda", rent: "locação" };

function creciOf({ public: { creci } }: Profile) {
  const { number, state, status, type } = creci;
  return number && state && type !== "intern" && !isInactive(status) ? `CRECI-${state} ${number}` : undefined;
}

export function SendProperty({ property }: { property: Property }) {
  const id = useId();
  const { data: user } = useCurrentUser();
  const profile = useProfile();
  const situation = useAuthorizationSituation(property);
  if (!user || profile.isPending || situation.isPending) {
    return (
      <Button type="button" disabled {...look}>
        {label}
      </Button>
    );
  }
  const creci = profile.data && creciOf(profile.data);
  const name = profile.data?.public.professional_name || user.name;
  const unauthorized = situation.data
    ?.filter(({ standing }) => standing !== "in_force" && standing !== "expiring")
    .map(({ purpose }) => purposes[purpose]);
  const notices = [
    !profile.data && "Não foi possível ler o seu CRECI. O texto vai sem ele.",
    profile.data && !creci && (
      <>
        O texto vai sem o seu CRECI, porque não há um ativo no seu perfil.{" "}
        <Link href={`${profilePath}?etapa=creci`} className="underline underline-offset-4">
          Conferir CRECI
        </Link>
      </>
    ),
    !unauthorized && "Não foi possível conferir a autorização deste imóvel.",
    unauthorized &&
      unauthorized.length > 0 &&
      `Sem autorização em vigor para ${unauthorized.join(" e ")}. Confira antes de enviar.`,
  ].filter(Boolean);
  return (
    <div className="space-y-2">
      <WhatsappLink
        label={label}
        text={textToSend(property, [name, creci].filter(Boolean).join(", "))}
        aria-describedby={notices.length > 0 ? id : undefined}
        {...look}
      />
      {notices.length > 0 && (
        <ul id={id} className="space-y-1 text-sm">
          {notices.map((notice, index) => (
            <li key={index} className="flex items-start gap-1.5">
              <Info className="mt-0.5 size-4 shrink-0" aria-hidden />
              <span>{notice}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
