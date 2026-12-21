"use client";

import { PageHeader } from "./page-header";
import { SettingsList, type Role } from "./settings-list";
import { SignOut } from "./sign-out";

const mockUser: { name: string; role: Role } = { name: "Corretor Exemplo", role: "owner" };
const mockSignOut = async () => {};

export function SettingsPage() {
  return (
    <div className="space-y-6">
      <PageHeader title="Configurações" />
      <SettingsList role={mockUser.role} />
      <SignOut name={mockUser.name} onSignOut={mockSignOut} />
    </div>
  );
}
