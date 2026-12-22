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

export type NavItem = { label: string; href: string; icon: LucideIcon; permission?: string };

export const navItems: NavItem[] = [
  { label: "Início", href: "/", icon: House },
  { label: "Clientes", href: "/clientes", icon: Users, permission: "customer:read" },
  { label: "Negócios", href: "/negocios", icon: KanbanSquare, permission: "customer:read" },
  { label: "Imóveis", href: "/imoveis", icon: Building2 },
  { label: "Afiliados", href: "/afiliados", icon: Handshake },
  { label: "Publicações", href: "/publicacoes", icon: Megaphone },
  { label: "Financeiro", href: "/financeiro", icon: Wallet, permission: "finance:access" },
  { label: "Configurações", href: "/configuracoes", icon: Settings },
];

export function canOpen({ permission }: NavItem, permissions: string[] = []) {
  return !permission || permissions.includes(permission);
}

export function isActive(pathname: string, href: string) {
  return href === "/" ? pathname === "/" : pathname === href || pathname.startsWith(`${href}/`);
}
