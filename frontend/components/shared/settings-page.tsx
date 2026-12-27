"use client";

import { signOut, useCurrentUser } from "@/lib/session";
import { PageHeader } from "./page-header";
import { SettingsList } from "./settings-list";
import { SignOut } from "./sign-out";

export function SettingsPage({
  missingProfileItems,
  children,
}: {
  missingProfileItems?: number;
  children?: React.ReactNode;
}) {
  const { data: user } = useCurrentUser();
  return (
    <div className="space-y-6">
      <PageHeader title="Configurações" />
      {user?.workspace && (
        <>
          <SettingsList
            permissions={user.workspace.permissions}
            missingProfileItems={missingProfileItems}
            hasContractTemplates={user.contract_templates_enabled}
          >
            {children}
          </SettingsList>
          <SignOut name={user.name} onSignOut={signOut} />
        </>
      )}
    </div>
  );
}
