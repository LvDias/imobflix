import Link from "next/link";

export type DealRef = { id: string; property_title?: string | null };

export function DealLink({ deal }: { deal: DealRef }) {
  return (
    <Link href={`/negocios/${deal.id}`} className="text-primary underline wrap-anywhere">
      {deal.property_title || "Negócio"}
    </Link>
  );
}
