"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useRef, useState } from "react";
import {
  Banknote,
  Bell,
  ChartLine,
  CreditCard,
  Ellipsis,
  FileUp,
  KeyRound,
  Landmark,
  Percent,
  ReceiptText,
  Scale,
  ScrollText,
  Settings2,
  Target,
  type LucideIcon,
} from "lucide-react";
import { cn } from "cn";
import { MenuCount } from "@/components/shared/menu-count";
import { isActive } from "@/components/shared/nav-items";
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { useCurrentUser } from "@/lib/session";
import { useMediaQuery } from "@/lib/use-media-query";
import { useBooks } from "../api/use-books";
import { useChargeCount, useCommissionCounts, useRentalFeeCounts } from "../api/use-counts";
import { useFinanceAddress } from "./use-finance-address";

type FinancePlace = { label: string; path: string; icon: LucideIcon; inRow?: "always" | "wide" };

const places: FinancePlace[] = [
  { label: "Resumo", path: "/financeiro", icon: ScrollText, inRow: "always" },
  { label: "Lançamentos", path: "/financeiro/lancamentos", icon: ReceiptText, inRow: "always" },
  { label: "Fluxo de caixa", path: "/financeiro/fluxo-de-caixa", icon: ChartLine, inRow: "wide" },
  { label: "Cartões", path: "/financeiro/cartoes", icon: CreditCard, inRow: "wide" },
  { label: "Cobranças", path: "/financeiro/avisos", icon: Bell, inRow: "always" },
  { label: "Metas", path: "/financeiro/metas", icon: Target, inRow: "wide" },
  { label: "Dívidas", path: "/financeiro/dividas", icon: Banknote },
  { label: "Patrimônio", path: "/financeiro/patrimonio", icon: Landmark },
  { label: "Conciliação", path: "/financeiro/conciliacao", icon: Scale },
  { label: "Comissões", path: "/financeiro/comissoes", icon: Percent },
  { label: "Taxas de aluguel", path: "/financeiro/taxas-de-aluguel", icon: KeyRound },
  { label: "Importar extrato", path: "/financeiro/importar", icon: FileUp },
  { label: "Ajustes", path: "/financeiro/ajustes", icon: Settings2 },
];

const rowItemClass = "relative flex h-11 items-center px-0.5 text-sm min-[360px]:px-1.5 whitespace-nowrap rounded-t-md hover:bg-accent hover:text-accent-foreground md:px-3";
const rowActiveClass =
  "font-semibold after:absolute after:inset-x-0 after:bottom-0 after:h-[3px] after:rounded-t-full after:bg-primary";

export function FinanceNav() {
  const pathname = usePathname();
  const wide = useMediaQuery("(min-width: 768px)");
  const { livro, href } = useFinanceAddress();
  const { data: books = [] } = useBooks();
  const { data: user } = useCurrentUser();
  const { data: charges } = useChargeCount(livro ?? undefined);
  const [open, setOpen] = useState(false);
  const navigating = useRef(false);

  const seesBusiness = books.some(({ kind }) => kind === "business");
  const managesBooks = user?.workspace?.permissions.includes("finance:manage") ?? false;
  const seesCommissions = seesBusiness || managesBooks;
  const seesFees = seesCommissions && user?.rental_fees_enabled === true;
  const { data: commissions } = useCommissionCounts(seesCommissions);
  const { data: fees } = useRentalFeeCounts(seesFees);
  const isOpen = ({ path }: FinancePlace) =>
    path === "/financeiro" ? pathname === path : isActive(pathname, path);
  const counts: Record<string, number | undefined> = {
    "/financeiro/avisos": charges,
    "/financeiro/comissoes": commissions && commissions.to_review + commissions.issues,
    "/financeiro/taxas-de-aluguel": fees && fees.to_review + fees.issues,
  };
  const visible = places.filter(({ path }) => {
    if (path === "/financeiro/conciliacao") return seesBusiness;
    if (path === "/financeiro/comissoes") return seesCommissions;
    if (path === "/financeiro/taxas-de-aluguel") return seesFees;
    return true;
  });
  const inRow = ({ inRow }: FinancePlace) => inRow === "always" || (wide && inRow === "wide");
  const inSheet = visible.filter((place) => !inRow(place));

  return (
    <nav aria-label="Financeiro" className="border-b">
      <ul className="flex justify-between md:justify-start large-text:flex-wrap">
        {visible.filter(inRow).map((place) => (
          <li key={place.path}>
            <Link
              href={href(place.path)}
              aria-current={isOpen(place) ? "page" : undefined}
              className={cn(rowItemClass, isOpen(place) && rowActiveClass)}
            >
              <span>
                {place.label}
                <MenuCount count={counts[place.path]} />
              </span>
            </Link>
          </li>
        ))}
        <li>
          <Sheet open={open} onOpenChange={setOpen}>
            <SheetTrigger
              aria-label="Mais em Financeiro"
              className={cn(rowItemClass, "gap-1", inSheet.some(isOpen) && rowActiveClass)}
            >
              <Ellipsis className="size-4 max-md:hidden" aria-hidden />
              Mais
            </SheetTrigger>
            <SheetContent
              side={wide ? "right" : "bottom"}
              className="max-h-dvh pb-[env(safe-area-inset-bottom)]"
              aria-describedby={undefined}
              onCloseAutoFocus={(event) => {
                if (!navigating.current) return;
                navigating.current = false;
                event.preventDefault();
              }}
            >
              <SheetHeader className="pr-14">
                <SheetTitle>Mais em Financeiro</SheetTitle>
              </SheetHeader>
              <ul className="min-h-0 overflow-y-auto px-2 pb-4">
                {inSheet.map((place) => {
                  const Icon = place.icon;
                  return (
                    <li key={place.path}>
                      <Link
                        href={href(place.path)}
                        aria-current={isOpen(place) ? "page" : undefined}
                        onClick={() => {
                          navigating.current = !isOpen(place);
                          setOpen(false);
                        }}
                        className={cn(
                          "flex min-h-12 items-center gap-3 rounded-md px-3 text-base",
                          isOpen(place) && "bg-accent font-semibold text-accent-foreground",
                        )}
                      >
                        <Icon className="size-5" aria-hidden />
                        <span>
                          {place.label}
                          <MenuCount count={counts[place.path]} />
                        </span>
                      </Link>
                    </li>
                  );
                })}
              </ul>
            </SheetContent>
          </Sheet>
        </li>
      </ul>
    </nav>
  );
}
