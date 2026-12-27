import Link from "next/link";
import { MessageCircle } from "lucide-react";
import { cn } from "cn";

const looks = {
  solid: "border-transparent bg-(--site-accent) text-label-foreground hover:shadow-[inset_0_0_0_10rem_#0000001f]",
  outline: "border-input bg-background text-foreground hover:bg-muted",
};

export type Look = keyof typeof looks;

export const buttonClass = (look: Look, className?: string) =>
  cn(
    "inline-flex min-h-11 max-w-full items-center justify-center gap-2 border px-5 py-2 text-center font-semibold disabled:opacity-50 [&_svg]:size-5 [&_svg]:shrink-0",
    looks[look],
    className,
  );

export const linkClass = "text-(--site-accent) underline underline-offset-[0.2em]";

export function SiteButtonLink({ look = "solid", className, ...link }: React.ComponentProps<typeof Link> & { look?: Look }) {
  return <Link prefetch={false} className={buttonClass(look, className)} {...link} />;
}

export function OutsideLink({ children, ...link }: Omit<React.ComponentProps<"a">, "target" | "rel">) {
  return (
    <a target="_blank" rel="noopener noreferrer" {...link}>
      {children}{" "}
      <span className="sr-only">(abre em nova aba)</span>
    </a>
  );
}

export function WhatsappButton({ href, look = "outline", className }: { href: string; look?: Look; className?: string }) {
  return (
    <OutsideLink href={href} className={buttonClass(look, className)}>
      <MessageCircle aria-hidden />
      <span>Conversar no WhatsApp</span>
    </OutsideLink>
  );
}
