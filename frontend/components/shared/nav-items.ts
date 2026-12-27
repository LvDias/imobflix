import {
  Building2,
  CalendarDays,
  Globe,
  Handshake,
  House,
  KanbanSquare,
  LayoutDashboard,
  Megaphone,
  Settings,
  Users,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import type { components } from "@/lib/api/schema";

type User = components["schemas"]["CurrentUserDto"];

export type NavItem = {
  label: string;
  href: string;
  icon: LucideIcon;
  permission?: string;
  // While it is off, the item and its address do not exist.
  flag?: "properties_enabled" | "site_enabled";
  // Without the permission it does not exist either, instead of being refused.
  isHidden?: true;
  // On the phone it is always in "Mais".
  staysInMore?: true;
  isSoon?: true;
};

export const navItems: NavItem[] = [
  { label: "Início", href: "/", icon: House },
  { label: "Painel", href: "/painel", icon: LayoutDashboard },
  { label: "Clientes", href: "/clientes", icon: Users, permission: "customer:read" },
  { label: "Negócios", href: "/negocios", icon: KanbanSquare, permission: "customer:read" },
  { label: "Agenda", href: "/agenda", icon: CalendarDays, permission: "customer:read" },
  { label: "Financeiro", href: "/financeiro", icon: Wallet, permission: "finance:access" },
  { label: "Imóveis", href: "/imoveis", icon: Building2, permission: "property:read", flag: "properties_enabled" },
  {
    label: "Meu site",
    href: "/meu-site",
    icon: Globe,
    permission: "workspace:write",
    flag: "site_enabled",
    isHidden: true,
    staysInMore: true,
  },
  { label: "Afiliados", href: "/afiliados", icon: Handshake, isSoon: true },
  { label: "Publicações", href: "/publicacoes", icon: Megaphone, isSoon: true },
  { label: "Configurações", href: "/configuracoes", icon: Settings },
];

const directOnPhone = ["/", "/clientes", "/negocios", "/imoveis", "/financeiro"];
const placesOnPhone = 4;

// A page that is not ready never takes a direct place: the next one that the person opens does.
export function phoneItems(opens: (item: NavItem) => boolean) {
  const items = navItems.filter(opens);
  const ready = items.filter(({ isSoon, staysInMore }) => !isSoon && !staysInMore);
  const preferred = directOnPhone.flatMap((href) => ready.filter((item) => item.href === href));
  const direct = [...new Set([...preferred, ...ready])].slice(0, placesOnPhone);
  return { direct, more: items.filter((item) => !direct.includes(item)) };
}

export const isTurnedOn = ({ flag }: NavItem, user: User | undefined) => !flag || user?.[flag] === true;

export function canOpen(item: NavItem, user: User | undefined) {
  const { permission } = item;
  return isTurnedOn(item, user) && (!permission || (user?.workspace?.permissions.includes(permission) ?? false));
}

export function isActive(pathname: string, href: string) {
  return href === "/" ? pathname === "/" : pathname === href || pathname.startsWith(`${href}/`);
}
