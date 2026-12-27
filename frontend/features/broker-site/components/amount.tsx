import { cn } from "cn";
import { reais } from "../text";

// The advance of each sign, in em: the widest of Federo and Geist, which is there while the other does not come.
const advances: Record<string, number> = {
  "0": 0.663, "1": 0.384, "2": 0.619, "3": 0.613, "4": 0.615, "5": 0.626, "6": 0.624, "7": 0.524, "8": 0.604, "9": 0.624,
  ".": 0.215, ",": 0.22, R: 0.672, $: 0.629, "\u00a0": 0.25,
};

const widthOf = (text: string) => [...text].reduce((total, sign) => total + (advances[sign] ?? 0.67), 0.05);

// The room of an amount of the bar in its usual size.
export const barRoom = (cents: number) => `${(widthOf(reais(cents)) * 1.375).toFixed(3)}rem`;

const sizes = {
  card: "[--least:26px] [--usual:1.625rem]",
  page: "[--least:32px] [--usual:clamp(2rem,1.6rem+1.4vw,2.5rem)]",
  bar: "[--least:22px] [--usual:1.375rem]",
};

// An amount in one line. "R$" and every digit are always together and on sight (`site.css`).
export function Amount({ cents, size, className }: { cents: number; size: keyof typeof sizes; className?: string }) {
  const text = reais(cents);
  return (
    <span
      className={cn("site-amount block", sizes[size], className)}
      style={{ "--wide": widthOf(text).toFixed(3) } as React.CSSProperties}
    >
      <span className="site-display">{text}</span>
    </span>
  );
}
