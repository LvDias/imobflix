import { PageTitle } from "./page-title";

export function PageHeader({
  title,
  description,
  details,
  before,
  actions,
}: {
  title: string;
  description?: string;
  details?: React.ReactNode;
  before?: React.ReactNode;
  actions?: React.ReactNode;
}) {
  return (
    <header className="space-y-2">
      {before}
      <div className="flex flex-col gap-3 md:flex-row md:items-start md:justify-between">
        <div className="space-y-1">
          <PageTitle>{title}</PageTitle>
          {description && <p className="text-sm text-muted-foreground">{description}</p>}
          {details}
        </div>
        {actions}
      </div>
    </header>
  );
}
