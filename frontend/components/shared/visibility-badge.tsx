import { Globe, Lock } from "lucide-react";
import { Badge } from "@/components/ui/badge";

export function VisibilityBadge({ visibility }: { visibility: "public" | "private" }) {
  const Icon = visibility === "public" ? Globe : Lock;
  return (
    <Badge variant="outline">
      <Icon aria-hidden />
      {visibility === "public" ? "Público" : "Privado"}
    </Badge>
  );
}
