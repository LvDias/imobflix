import type { HeadingRef } from "../../shared/components/record-sheet";

export function SectionHeader({
  id,
  title,
  headingRef,
  action,
  children,
}: {
  id: string;
  title: string;
  headingRef: HeadingRef;
  action: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div className="flex flex-col gap-3 md:flex-row md:items-start md:justify-between">
      <div className="space-y-1">
        <h2 id={id} ref={headingRef} tabIndex={-1} className="scroll-mt-20 text-base font-semibold">
          {title}
        </h2>
        <div className="max-w-prose space-y-1 text-sm text-muted-foreground">{children}</div>
      </div>
      {action}
    </div>
  );
}
