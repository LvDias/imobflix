"use client";

import { usePathname } from "next/navigation";
import { useCurrentUser } from "@/lib/session";
import { ErrorState } from "./error-state";
import { pageForbidden } from "./messages";
import { canOpen, isActive, navItems } from "./nav-items";
import { PageHeader } from "./page-header";

export function PagePermission({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const { data: user } = useCurrentUser();
  const area = navItems.find(({ href }) => isActive(pathname, href));
  if (!area || canOpen(area, user?.workspace?.permissions)) return children;
  return (
    <div className="space-y-6">
      <PageHeader title={area.label} />
      <ErrorState {...pageForbidden} />
    </div>
  );
}
