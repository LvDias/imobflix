import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";

// Only where the whole number is already on the screen.
export function ReachLinks({ name, phone }: { name: string; phone: string }) {
  return (
    <div className="flex flex-wrap gap-2">
      <WhatsappLink phone={phone} name={name} variant="outline" className="h-11 md:h-9" />
      <CallLink phone={phone} name={name} />
    </div>
  );
}

export function CallLink({ name, phone }: { name: string; phone: string }) {
  return (
    <Button asChild variant="outline" className="h-11 md:h-9">
      <a href={`tel:${phone}`} aria-label={`Ligar: ${name}`}>
        Ligar
      </a>
    </Button>
  );
}
