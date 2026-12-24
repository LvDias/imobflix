import Link from "next/link";

export function FirstStep({ href, text, children }: { href: string; text?: string; children: React.ReactNode }) {
  return (
    <p className="flex flex-wrap items-center gap-x-2 text-sm">
      {text}
      <Link href={href} className="inline-flex min-h-11 items-center text-primary underline">
        {children}
      </Link>
    </p>
  );
}
