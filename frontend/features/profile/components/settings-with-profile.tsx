"use client";

import { SettingsPage } from "@/components/shared/settings-page";
import { useProfile } from "../api/use-profile";

export function SettingsWithProfile({ children }: { children?: React.ReactNode }) {
  const { data: profile } = useProfile();
  return <SettingsPage missingProfileItems={profile?.missing_publishing_items.length}>{children}</SettingsPage>;
}
