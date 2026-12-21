import Link from "next/link";
import { ChevronRight, Gauge, ScrollText, ShieldCheck, UserRound, Users, type LucideIcon } from "lucide-react";
import { Card } from "@/components/ui/card";

export type Role = "owner" | "admin" | "broker" | "finance" | "assistant";

type SettingsItem = { label: string; href: string; icon: LucideIcon; description: string; managersOnly?: boolean };

function profileDescription(missingItems: number) {
  if (missingItems === 0) return "Seus dados profissionais.";
  if (missingItems === 1) return "Falta 1 item para publicar imóveis.";
  return `Faltam ${missingItems} itens para publicar imóveis.`;
}

export function SettingsList({ role, missingProfileItems = 0 }: { role: Role; missingProfileItems?: number }) {
  const items: SettingsItem[] = [
    {
      label: "Perfil",
      href: "/configuracoes/perfil",
      icon: UserRound,
      description: profileDescription(missingProfileItems),
    },
    {
      label: "Segurança",
      href: "/configuracoes/seguranca",
      icon: ShieldCheck,
      description: "Senha, verificação em duas etapas e sessões.",
    },
    {
      label: "Plano e uso",
      href: "/configuracoes/plano",
      icon: Gauge,
      description: "Seu plano e o uso deste mês.",
      managersOnly: true,
    },
    {
      label: "Membros",
      href: "/configuracoes/membros",
      icon: Users,
      description: "Quem ajuda você e o que cada pessoa pode fazer.",
    },
    {
      label: "Auditoria",
      href: "/configuracoes/auditoria",
      icon: ScrollText,
      description: "Histórico de alterações feitas na conta, por quem e por qual canal.",
      managersOnly: true,
    },
  ];
  const isManager = role === "owner" || role === "admin";
  return (
    <Card className="gap-0 py-0">
      <ul className="divide-y">
        {items
          .filter((item) => isManager || !item.managersOnly)
          .map(({ label, href, icon: Icon, description }) => (
            <li key={href}>
              <Link href={href} className="flex min-h-14 items-center gap-3 rounded-lg px-4 py-2 hover:bg-accent">
                <Icon className="size-5 shrink-0 text-muted-foreground" aria-hidden />
                <span className="flex-1">
                  <span className="block font-semibold">{label}</span>
                  <span className="block text-sm text-muted-foreground">{description}</span>
                </span>
                <ChevronRight className="size-5 shrink-0 text-muted-foreground" aria-hidden />
              </Link>
            </li>
          ))}
      </ul>
    </Card>
  );
}
