import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import { useBackToList } from "./back-to-list";

// Apart from the page: useRouter draws its caller again at every navigation, also while Next keeps the page hidden,
// and a page drawn again there loses what its queries no longer hold.
export function BackLink({ href, children }: { href: string; children: React.ReactNode }) {
  const { onClick } = useBackToList(href);
  return (
    <Link
      href={href}
      onClick={onClick}
      className="inline-flex min-h-11 items-center gap-1 rounded-md text-sm text-primary underline md:min-h-0"
    >
      <ArrowLeft className="size-4" aria-hidden />
      {children}
    </Link>
  );
}
