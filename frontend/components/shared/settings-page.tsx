"use client";

import { signOut, useCurrentUser } from "@/lib/session";
import { PageHeader } from "./page-header";
import { SettingsList } from "./settings-list";
import { SignOut } from "./sign-out";

export function SettingsPage() {
  const { data: user } = useCurrentUser();
  return (
    <div className="space-y-6">
      <PageHeader title="Configurações" />
      {user?.workspace && (
        <>
          <SettingsList permissions={user.workspace.permissions} />
          <SignOut name={user.name} onSignOut={signOut} />
        </>
      )}
    </div>
  );
}
