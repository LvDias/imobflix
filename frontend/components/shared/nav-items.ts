import {
  Building2,
  CalendarDays,
  Handshake,
  House,
  KanbanSquare,
  Megaphone,
  Settings,
  Users,
  Wallet,
  type LucideIcon,
} from "lucide-react";

export type NavItem = { label: string; href: string; icon: LucideIcon; permission?: string; isSoon?: true };

export const navItems: NavItem[] = [
  { label: "Início", href: "/", icon: House },
  { label: "Clientes", href: "/clientes", icon: Users, permission: "customer:read" },
  { label: "Negócios", href: "/negocios", icon: KanbanSquare, permission: "customer:read" },
  { label: "Agenda", href: "/agenda", icon: CalendarDays, permission: "customer:read" },
  { label: "Financeiro", href: "/financeiro", icon: Wallet, permission: "finance:access" },
  { label: "Imóveis", href: "/imoveis", icon: Building2, isSoon: true },
  { label: "Afiliados", href: "/afiliados", icon: Handshake, isSoon: true },
  { label: "Publicações", href: "/publicacoes", icon: Megaphone, isSoon: true },
  { label: "Configurações", href: "/configuracoes", icon: Settings },
];

const directOnPhone = ["/", "/clientes", "/negocios", "/financeiro"];

// A page that is not ready never takes a direct place: the next one that the person opens does.
export function phoneItems(opens: (item: NavItem) => boolean) {
  const items = navItems.filter(opens);
  const isDirect = ({ href }: NavItem) => directOnPhone.includes(href);
  const ready = items.filter(({ isSoon }) => !isSoon);
  const direct = [...ready.filter(isDirect), ...ready.filter((item) => !isDirect(item))].slice(0, directOnPhone.length);
  return { direct, more: items.filter((item) => !direct.includes(item)) };
}

export function canOpen({ permission }: NavItem, permissions: string[] = []) {
  return !permission || permissions.includes(permission);
}

export function isActive(pathname: string, href: string) {
  return href === "/" ? pathname === "/" : pathname === href || pathname.startsWith(`${href}/`);
}
