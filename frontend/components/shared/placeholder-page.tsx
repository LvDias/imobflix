import { EmptyState } from "./empty-state";
import { PageHeader } from "./page-header";
import { navItems } from "./nav-items";

export function PlaceholderPage({ href }: { href: string }) {
  const item = navItems.find((i) => i.href === href) ?? navItems[0];
  return (
    <div className="space-y-6">
      <PageHeader title={item.label} />
      <EmptyState
        icon={item.icon}
        title="Disponível em breve"
        description="Esta área ainda está em construção. Ela aparecerá aqui assim que estiver pronta."
      />
    </div>
  );
}
