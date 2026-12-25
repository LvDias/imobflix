"use client";

import { House } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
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

export function HomePage({
  entries,
  start,
  end,
}: {
  entries: HomeEntry[];
  start: React.ReactNode;
  end?: React.ReactNode;
}) {
  const { data: user } = useCurrentUser();
  const [first, ...others] = entries.filter(({ permission }) => user?.workspace?.permissions.includes(permission));
  if (!first) return <PlaceholderPage href="/" />;
  return (
    <div className="group/home space-y-6">
      <PageHeader title="Início" description={today.format(new Date())} />
      {start}
      <div className="grid gap-6 lg:grid-cols-2">
        <div className="peer min-w-0 empty:hidden">{first.block}</div>
        {others.length === 0 && (
          <div className="hidden peer-empty:block lg:col-span-2">
            <EmptyState
              icon={House}
              title="Nada para mostrar no Início ainda."
              description="As cobranças a vencer aparecem aqui quando você tiver acesso a um livro."
            />
          </div>
        )}
        {/* What comes after a notice that is not known yet waits for it. */}
        <div className="min-w-0 space-y-6 [&>:has([data-loading][hidden])~*]:hidden">
          {others.map(({ id, block }) => (
            <div key={id} className="empty:hidden">
              {block}
            </div>
          ))}
        </div>
      </div>
      {/* Only when every block of the day has its size. A notice that arrives in `start` can still push it. */}
      <div className="empty:hidden group-has-[[data-loading]]/home:hidden">{end}</div>
    </div>
  );
}
