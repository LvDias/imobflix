import { cn } from "cn";
import { Badge } from "@/components/ui/badge";

export const labelColors = {
  gray: { name: "Cinza", className: "bg-label-gray" },
  red: { name: "Vermelho", className: "bg-label-red" },
  orange: { name: "Laranja", className: "bg-label-orange" },
  mustard: { name: "Mostarda", className: "bg-label-mustard" },
  green: { name: "Verde", className: "bg-label-green" },
  blue: { name: "Azul", className: "bg-label-blue" },
  purple: { name: "Roxo", className: "bg-label-purple" },
  pink: { name: "Rosa", className: "bg-label-pink" },
};

export type LabelColor = keyof typeof labelColors;
export type CustomerLabel = { id: string; name: string; color: LabelColor };

export function LabelBadge({ label }: { label: Pick<CustomerLabel, "name" | "color"> }) {
  return (
    <Badge className={cn("max-w-full shrink text-label-foreground", labelColors[label.color].className)}>
      <span className="truncate">{label.name}</span>
    </Badge>
  );
}
