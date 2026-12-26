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
      <span className="truncate large-text:whitespace-normal">{label.name}</span>
    </Badge>
  );
}

const isColor = (color: string): color is LabelColor => color in labelColors;

export const maxLabelsInCard = 3;

export function LabelBadges({
  labels,
  max = labels.length,
}: {
  labels: { id: string; name: string; color: string }[];
  max?: number;
}) {
  const hidden = labels.length - max;
  return (
    <>
      {labels.slice(0, max).map(({ id, name, color }) => (
        <LabelBadge key={id} label={{ name, color: isColor(color) ? color : "gray" }} />
      ))}
      {hidden > 0 && (
        <span className="text-xs">
          <span aria-hidden>+{hidden}</span>
          <span className="sr-only">
            e mais {hidden} {hidden === 1 ? "etiqueta" : "etiquetas"}
          </span>
        </span>
      )}
    </>
  );
}
