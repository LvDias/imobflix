export function Values({ children }: { children: React.ReactNode }) {
  return <dl className="grid gap-4 text-sm sm:grid-cols-2">{children}</dl>;
}

export function Value({ label, wide, children }: { label: string; wide?: boolean; children: React.ReactNode }) {
  return (
    <div className={wide ? "min-w-0 space-y-1 sm:col-span-2" : "min-w-0 space-y-1"}>
      <dt className="font-semibold">{label}</dt>
      <dd className="whitespace-pre-wrap wrap-anywhere tabular-nums">
        {children || <span className="text-muted-foreground">Não informado</span>}
      </dd>
    </div>
  );
}
