import Link from "next/link";
import {
  ChevronRight,
  FileText,
  Gauge,
  Globe,
  KanbanSquare,
  ScrollText,
  ShieldCheck,
  UserRound,
  Users,
  type LucideIcon,
} from "lucide-react";
import { Card } from "@/components/ui/card";

type SettingsItem = { label: string; href: string; icon: LucideIcon; description: string; permission?: string };

export function SettingsRow({ label, href, icon: Icon, description }: SettingsItem) {
  return (
    <li>
      <Link href={href} className="flex min-h-14 items-center gap-3 rounded-lg px-4 py-2 hover:bg-accent">
        <Icon className="size-5 shrink-0 text-muted-foreground" aria-hidden />
        <span className="flex-1">
          <span className="block font-semibold">{label}</span>
          <span className="block text-sm text-muted-foreground">{description}</span>
        </span>
        <ChevronRight className="size-5 shrink-0 text-muted-foreground" aria-hidden />
      </Link>
    </li>
  );
}

function profileDescription(missingItems: number) {
  if (missingItems === 0) return "Seus dados profissionais.";
  if (missingItems === 1) return "Falta 1 item no seu perfil.";
  return `Faltam ${missingItems} itens no seu perfil.`;
}

export function SettingsList({
  permissions,
  missingProfileItems = 0,
  hasContractTemplates = false,
  children,
}: {
  permissions: string[];
  missingProfileItems?: number;
  hasContractTemplates?: boolean;
  children?: React.ReactNode;
}) {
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
      description: "Senha, verificação em duas etapas, sessões e atividade.",
    },
    {
      label: "Plano e uso",
      href: "/configuracoes/plano",
      icon: Gauge,
      description: "Seu plano e o uso deste mês.",
      permission: "billing:read",
    },
    {
      label: "Membros",
      href: "/configuracoes/membros",
      icon: Users,
      description: "Quem ajuda você e o que cada pessoa pode fazer.",
    },
    {
      label: "Funil e etiquetas",
      href: "/configuracoes/funil",
      icon: KanbanSquare,
      description: "As etapas do quadro e as etiquetas.",
      permission: "customer:read",
    },
    {
      label: "Formulários do site",
      href: "/configuracoes/formularios",
      icon: Globe,
      description: "Receba no quadro quem preenche o formulário do seu site.",
      permission: "workspace:write",
    },
    ...(hasContractTemplates
      ? [
          {
            label: "Modelos de contrato",
            href: "/configuracoes/modelos",
            icon: FileText,
            description: "Seus textos de contrato e de autorização.",
            permission: "customer:manage",
          },
        ]
      : []),
    {
      label: "Auditoria",
      href: "/configuracoes/auditoria",
      icon: ScrollText,
      description: "Histórico de alterações feitas na conta, por quem e por qual canal.",
      permission: "audit:read",
    },
  ];
  return (
    <Card className="gap-0 py-0">
      <ul className="divide-y">
        {items
          .filter((item) => !item.permission || permissions.includes(item.permission))
          .map((item) => (
            <SettingsRow key={item.href} {...item} />
          ))}
        {children}
      </ul>
    </Card>
  );
}
