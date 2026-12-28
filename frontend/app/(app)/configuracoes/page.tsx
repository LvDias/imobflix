import type { Metadata } from "next";
import { AssistantSettingsRow } from "@/features/assistant/components/assistant-entry";
import { RemindersSettingsRow } from "@/features/customers/agenda/components/reminders-page";
import { SettingsWithProfile } from "@/features/profile/components/settings-with-profile";
import { PhotoLogoSettingsRow } from "@/features/properties/photo-logo/components/photo-logo-page";

export const metadata: Metadata = { title: "Configurações" };

export default function Page() {
  return (
    <SettingsWithProfile>
      <PhotoLogoSettingsRow />
      <RemindersSettingsRow />
      <AssistantSettingsRow />
    </SettingsWithProfile>
  );
}
