import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";

export function RowsSkeleton() {
  return (
    <div className="space-y-2">
      {Array.from({ length: 5 }, (_, index) => (
        <Skeleton key={index} className="h-14 w-full" />
      ))}
    </div>
  );
}

export function Rows({ children }: { children: React.ReactNode }) {
  return <ul className="divide-y rounded-xl border bg-card">{children}</ul>;
}

export function Row({ name, details, children }: { name: React.ReactNode; details?: string; children?: React.ReactNode }) {
  return (
    <li className="px-4 py-2">
      {name}
      {details && <p className="text-sm wrap-anywhere text-muted-foreground tabular-nums">{details}</p>}
      {children}
    </li>
  );
}

export function RowButton(props: React.ComponentProps<"button">) {
  return (
    <Button
      {...props}
      variant="link"
      className="h-auto min-h-11 max-w-full min-w-0 shrink justify-start px-0 py-1 text-left text-base wrap-anywhere whitespace-normal md:min-h-9 md:text-sm"
    />
  );
}

export function NewButton({ children, ...props }: React.ComponentProps<typeof Button>) {
  return (
    <Button {...props} className="h-11 max-md:w-full md:h-9">
      {children}
    </Button>
  );
}
