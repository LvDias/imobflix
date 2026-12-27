import type { Metadata } from "next";
import { AssistantSettingsRow } from "@/features/assistant/components/assistant-entry";
import { RemindersSettingsRow } from "@/features/customers/agenda/components/reminders-page";
import { SettingsWithProfile } from "@/features/profile/components/settings-with-profile";

export const metadata: Metadata = { title: "Configurações" };

export default function Page() {
  return (
    <SettingsWithProfile>
      <RemindersSettingsRow />
      <AssistantSettingsRow />
    </SettingsWithProfile>
  );
}
