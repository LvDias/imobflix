import type { Metadata } from "next";
import { AssistantSettingsRow } from "@/features/assistant/components/assistant-entry";
import { SettingsWithProfile } from "@/features/profile/components/settings-with-profile";

export const metadata: Metadata = { title: "Configurações" };

export default function Page() {
  return (
    <SettingsWithProfile>
      <AssistantSettingsRow />
    </SettingsWithProfile>
  );
}
