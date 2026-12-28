import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";

// Only where the whole number is already on the screen.
export function ReachLinks({ name, phone }: { name: string; phone: string }) {
  return (
    <div className="flex flex-wrap gap-2">
      <WhatsappLink phone={phone} name={name} variant="outline" className="h-11 md:h-9" />
      <CallLink phone={phone} name={name} variant="outline" className="h-11 md:h-9" />
    </div>
  );
}

type CallLinkProps = { name: string; phone: string; icon?: React.ReactNode } & Omit<React.ComponentProps<typeof Button>, "asChild" | "children">;

export function CallLink({ name, phone, icon, ...button }: CallLinkProps) {
  return (
    <Button asChild {...button}>
      <a href={`tel:${phone}`} aria-label={`Ligar: ${name}`}>
        {icon}
        Ligar
      </a>
    </Button>
  );
}
