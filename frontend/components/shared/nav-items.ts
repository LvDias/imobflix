import {
  Building2,
  Handshake,
  House,
  KanbanSquare,
  Megaphone,
  Settings,
  Users,
  Wallet,
  type LucideIcon,
} from "lucide-react";

export type NavItem = { label: string; href: string; icon: LucideIcon };

export const navItems: NavItem[] = [
  { label: "Início", href: "/", icon: House },
  { label: "Clientes", href: "/clientes", icon: Users },
  { label: "Negócios", href: "/negocios", icon: KanbanSquare },
  { label: "Imóveis", href: "/imoveis", icon: Building2 },
  { label: "Afiliados", href: "/afiliados", icon: Handshake },
  { label: "Publicações", href: "/publicacoes", icon: Megaphone },
  { label: "Financeiro", href: "/financeiro", icon: Wallet },
  { label: "Configurações", href: "/configuracoes", icon: Settings },
];

export function isActive(pathname: string, href: string) {
  return href === "/" ? pathname === "/" : pathname === href || pathname.startsWith(`${href}/`);
}
