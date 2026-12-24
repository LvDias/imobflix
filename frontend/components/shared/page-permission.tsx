"use client";

import { usePathname } from "next/navigation";
import { useCurrentUser } from "@/lib/session";
import { ErrorState } from "./error-state";
import { pageForbidden } from "./messages";
import { canOpen, isActive, isTurnedOn, navItems } from "./nav-items";
import { PageHeader } from "./page-header";
import { PageNotFound } from "./page-not-found";
import { useTabTitle } from "./use-tab-title";

export function PagePermission({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const { data: user } = useCurrentUser();
  const area = navItems.find(({ href }) => isActive(pathname, href));
  if (!area || canOpen(area, user)) return children;
  if (!isTurnedOn(area, user)) return <TurnedOff />;
  return (
    <div className="space-y-6">
      <PageHeader title={area.label} />
      <ErrorState {...pageForbidden} />
    </div>
  );
}

function TurnedOff() {
  useTabTitle("Página não encontrada");
  return <PageNotFound />;
}
