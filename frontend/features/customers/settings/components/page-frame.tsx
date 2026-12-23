"use client";

import { ErrorState } from "@/components/shared/error-state";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { useCurrentUser } from "@/lib/session";

export const usePermissions = () => useCurrentUser().data?.workspace?.permissions ?? [];

export function PageFrame({
  permission,
  children,
  ...header
}: {
  title: string;
  description?: string;
  permission: string;
  children: React.ReactNode;
}) {
  const permitted = usePermissions().includes(permission);
  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader
        title={header.title}
        description={permitted ? header.description : undefined}
        before={<SettingsBackLink />}
      />
      {permitted ? children : <ErrorState {...pageForbidden} />}
    </div>
  );
}
