"use client";

import { Bell } from "lucide-react";
import { ErrorState } from "@/components/shared/error-state";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { SettingsRow } from "@/components/shared/settings-list";
import { Card } from "@/components/ui/card";
import { useCurrentUser } from "@/lib/session";
import { PushReminders } from "./push-reminders";
import { SoundReminders } from "./sound-reminders";

const title = "Avisos da agenda";

const useCanBeReminded = () => useCurrentUser().data?.workspace?.permissions.includes("customer:read") ?? false;

export function RemindersPage() {
  const canBeReminded = useCanBeReminded();
  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader title={title} before={<SettingsBackLink />} />
      {canBeReminded ? (
        <Card className="gap-0 p-4">
          <SoundReminders />
          <PushReminders />
        </Card>
      ) : (
        <ErrorState {...pageForbidden} />
      )}
    </div>
  );
}

export function RemindersSettingsRow() {
  if (!useCanBeReminded()) return null;
  return (
    <SettingsRow
      label={title}
      href="/configuracoes/avisos"
      icon={Bell}
      description="Um aviso com som antes e na hora de cada follow-up."
    />
  );
}
