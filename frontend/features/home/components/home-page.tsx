"use client";

import { PageHeader } from "@/components/shared/page-header";
import { PlaceholderPage } from "@/components/shared/placeholder-page";
import { useCurrentUser } from "@/lib/session";

const today = new Intl.DateTimeFormat("pt-BR", {
  timeZone: "America/Sao_Paulo",
  weekday: "long",
  day: "numeric",
  month: "long",
});

export type HomeEntry = { id: string; permission: string; block: React.ReactNode };

export function HomePage({ entries, start }: { entries: HomeEntry[]; start: React.ReactNode }) {
  const { data: user } = useCurrentUser();
  const [first, ...others] = entries.filter(({ permission }) => user?.workspace?.permissions.includes(permission));
  if (!first) return <PlaceholderPage href="/" />;
  return (
    <div className="space-y-6">
      <PageHeader title="Início" description={today.format(new Date())} />
      {start}
      <div className="grid gap-6 lg:grid-cols-2">
        <div className="min-w-0">{first.block}</div>
        <div className="min-w-0 space-y-6">
          {others.map(({ id, block }) => (
            <div key={id} className="empty:hidden">
              {block}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
