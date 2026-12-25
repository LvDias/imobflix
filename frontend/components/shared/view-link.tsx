import Link from "next/link";
import { cn } from "cn";

export function ViewLink({ active, ...props }: React.ComponentProps<typeof Link> & { active: boolean }) {
  return (
    <Link
      {...props}
      scroll={false}
      aria-current={active ? "page" : undefined}
      className={cn(
        "relative flex min-h-11 items-center px-3 text-sm whitespace-nowrap large-text:whitespace-normal rounded-t-md hover:bg-accent hover:text-accent-foreground",
        active &&
          "font-semibold after:absolute after:inset-x-0 after:bottom-0 after:h-[3px] after:rounded-t-full after:bg-primary",
      )}
    />
  );
}
