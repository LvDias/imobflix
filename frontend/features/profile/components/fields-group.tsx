import { useId } from "react";
import { VisibilityBadge } from "@/components/shared/visibility-badge";

export function FieldsGroup({
  title,
  visibility,
  purpose,
  children,
}: {
  title: string;
  visibility: "public" | "private";
  purpose?: string;
  children: React.ReactNode;
}) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="space-y-6">
      <div className="space-y-1">
        <h3 id={id} className="flex flex-wrap items-center gap-2 text-sm font-semibold">
          {title}
          <VisibilityBadge visibility={visibility} />
        </h3>
        {purpose && <p className="text-sm text-muted-foreground">{purpose}</p>}
      </div>
      {children}
    </section>
  );
}
