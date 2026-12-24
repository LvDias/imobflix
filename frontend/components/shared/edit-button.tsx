import { Button } from "@/components/ui/button";

export function EditButton({
  label = "Editar",
  of,
  ...props
}: Omit<React.ComponentProps<typeof Button>, "children"> & { label?: string; of: string }) {
  return (
    <Button variant="outline" type="button" className="h-11 md:h-9" {...props}>
      {label} <span className="sr-only">{of}</span>
    </Button>
  );
}
