import Link from "next/link";
import { useRouter } from "next/navigation";
import { toast } from "sonner";
import { ArrowLeft } from "lucide-react";
import { useBackToList } from "@/components/shared/back-to-list";
import { failureText } from "@/components/shared/failure-text";
import { renewSession } from "../api/renew-session";
import { isOfTheArea } from "./area-context";

export const queuePath = "/equipe/creci";

export const opensElsewhere = (event: React.MouseEvent) => event.metaKey || event.ctrlKey || event.shiftKey || event.altKey;

// The server of the pages answers 404 to a session whose access is over, and cannot renew it: it is renewed before.
export function AreaLink({ href, onClick, ...props }: React.ComponentProps<"a"> & { href: string }) {
  const router = useRouter();
  return (
    <Link
      {...props}
      href={href}
      prefetch={false}
      onClick={(event) => {
        onClick?.(event);
        if (event.defaultPrevented || opensElsewhere(event)) return;
        event.preventDefault();
        renewSession().then(
          () => router.push(href),
          (error) => {
            if (error instanceof Error && !isOfTheArea(error)) toast.error(failureText(error));
          },
        );
      }}
    />
  );
}

export function BackToQueue({ children = "CRECI" }: { children?: React.ReactNode }) {
  const { onClick } = useBackToList(queuePath);
  return (
    <AreaLink
      href={queuePath}
      onClick={onClick}
      className="inline-flex min-h-11 items-center gap-1 rounded-md text-sm text-primary underline md:min-h-0"
    >
      <ArrowLeft className="size-4" aria-hidden />
      {children}
    </AreaLink>
  );
}
