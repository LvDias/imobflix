import { TriangleAlert } from "lucide-react";
import Link from "next/link";
import { SupportContact } from "@/components/shared/support-contact";
import { Button } from "@/components/ui/button";
import type { Participation } from "../api/use-catalogue";

type Way = { reason: string; step?: string; label?: string };

const ways: Record<Participation["missing"][number], Way> = {
  professional_name: { reason: "Falta o nome profissional no seu perfil.", step: "identificacao" },
  document: { reason: "Falta o documento no seu perfil.", step: "identificacao" },
  creci: { reason: "O CRECI do seu perfil não está ativo.", step: "creci", label: "Conferir CRECI" },
  listed_creci: { reason: "O CRECI do seu perfil não é o que conferimos." },
  creci_check: { reason: "O CRECI do seu perfil não passou na nossa conferência.", step: "creci", label: "Ver no perfil" },
  photo: { reason: "Falta a foto no seu perfil.", step: "identificacao" },
  address: { reason: "Falta o seu endereço no perfil.", step: "contato" },
  service_area: { reason: "Falta a área de atuação no seu perfil.", step: "atuacao" },
};

function SupportLink() {
  const email = process.env.NEXT_PUBLIC_SUPPORT_EMAIL;
  if (!email) return <SupportContact />;
  return (
    <Button asChild variant="outline" className="h-11 md:h-9">
      <a href={`mailto:${email}`}>Falar com o suporte</a>
    </Button>
  );
}

// One reason at a time, as each has its own way: the next one appears when this is solved.
export function ClosedBlock({ participation: { has_offers, is_blocked, missing } }: { participation: Participation }) {
  const [first] = missing;
  const way = !is_blocked && first ? ways[first] : undefined;
  return (
    <div className="space-y-4 rounded-xl border p-4">
      <p className="flex items-start gap-2 font-semibold">
        <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden />
        {way ? "O catálogo está fechado para você agora." : "O catálogo está fechado para você. Fale com o suporte."}
      </p>
      {way && <p className="text-sm">{way.reason}</p>}
      {way?.step ? (
        <Button asChild variant="outline" className="h-11 md:h-9">
          <Link href={`/configuracoes/perfil?etapa=${way.step}`}>{way.label ?? "Ir para o perfil"}</Link>
        </Button>
      ) : (
        <SupportLink />
      )}
      {way && has_offers && (
        <p className="text-sm text-muted-foreground">
          Seus imóveis também saíram do catálogo, e voltam quando isso for resolvido. Os endereços liberados não abrem agora, e
          podem precisar de novo pedido.
        </p>
      )}
    </div>
  );
}
