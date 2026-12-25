import { Button } from "@/components/ui/button";

// The number as the API gives it, with the country: "+5562999990000".
export function WhatsappLink({
  phone,
  text,
  name,
  ...button
}: { phone: string; text?: string; name?: string } & Omit<React.ComponentProps<typeof Button>, "asChild" | "children">) {
  return (
    <Button asChild {...button}>
      <a
        href={`https://wa.me/${phone.replace(/\D/g, "")}${text ? `?text=${encodeURIComponent(text)}` : ""}`}
        target="_blank"
        rel="noopener noreferrer"
        aria-label={`Escrever no WhatsApp${name ? `: ${name}` : ""} (abre em nova aba)`}
      >
        Escrever no WhatsApp
      </a>
    </Button>
  );
}

// Only where the whole number is already on the screen.
export function ReachLinks({ name, phone }: { name: string; phone: string }) {
  return (
    <div className="flex flex-wrap gap-2">
      <WhatsappLink phone={phone} name={name} variant="outline" className="h-11 md:h-9" />
      <Button asChild variant="outline" className="h-11 md:h-9">
        <a href={`tel:${phone}`} aria-label={`Ligar: ${name}`}>
          Ligar
        </a>
      </Button>
    </div>
  );
}
