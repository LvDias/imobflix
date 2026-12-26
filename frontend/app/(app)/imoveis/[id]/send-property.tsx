"use client";

import { Info } from "lucide-react";
import { useId } from "react";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";
import { useAuthorizationSituation } from "@/features/customers/properties/api/use-authorizations";
import { useSignature } from "@/features/profile/components/use-signature";
import type { Property } from "@/features/properties/shared/api/use-properties";
import { textToSend } from "@/features/properties/shared/text-to-send";

const label = "Enviar no WhatsApp";
const look = { variant: "outline", className: "h-11 md:h-9" } as const;
const purposes = { sale: "venda", rent: "locação" };

export function SendProperty({ property }: { property: Property }) {
  const id = useId();
  const signed = useSignature();
  const situation = useAuthorizationSituation(property);
  if (!signed || situation.isPending) {
    return (
      <Button type="button" disabled {...look}>
        {label}
      </Button>
    );
  }
  const unauthorized = situation.data
    ?.filter(({ standing }) => standing !== "in_force" && standing !== "expiring")
    .map(({ purpose }) => purposes[purpose]);
  const notices = [
    ...signed.notices,
    !unauthorized && "Não foi possível conferir a autorização deste imóvel.",
    unauthorized &&
      unauthorized.length > 0 &&
      `Sem autorização em vigor para ${unauthorized.join(" e ")}. Confira antes de enviar.`,
  ].filter(Boolean);
  return (
    <div className="space-y-2">
      <WhatsappLink
        label={label}
        text={textToSend(property, signed.signature)}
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
