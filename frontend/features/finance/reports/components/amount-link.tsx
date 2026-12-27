import Link from "next/link";
import { Money } from "@/components/shared/money-text";

export function AmountLink({
  label,
  part,
  target = "ver lançamentos",
  href,
  ...money
}: React.ComponentProps<typeof Money> & { label: string; part?: "total" | "efetivado"; target?: string; href: string }) {
  return (
    <Link href={href} className="inline-flex min-h-6 items-center underline-offset-4 hover:underline focus-visible:underline">
      <span>
        <span className="sr-only">
          {label},{part && ` ${part},`}
        </span>{" "}
        <Money {...money} />
        <span className="sr-only">, {target}</span>
      </span>
    </Link>
  );
}
