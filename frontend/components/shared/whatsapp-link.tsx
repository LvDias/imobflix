import { Button } from "@/components/ui/button";

type WhatsappLinkProps = {
  // As the API gives it, with the country: "+5562999990000". Without one, WhatsApp asks for the conversation.
  phone?: string;
  text?: string;
  label?: string;
  // On the screen, where the label does not fit. Part of it, so that who speaks to the phone finds the link.
  shown?: string;
  name?: string;
  icon?: React.ReactNode;
} & Omit<React.ComponentProps<typeof Button>, "asChild" | "children">;

export function WhatsappLink({ phone = "", text, label = "Escrever no WhatsApp", shown = label, name, icon, ...button }: WhatsappLinkProps) {
  return (
    <Button asChild {...button}>
      <a
        href={`https://wa.me/${phone.replace(/\D/g, "")}${text ? `?text=${encodeURIComponent(text)}` : ""}`}
        target="_blank"
        rel="noopener noreferrer"
        aria-label={`${label}${name ? `: ${name}` : ""} (abre em nova aba)`}
      >
        {icon}
        {shown}
      </a>
    </Button>
  );
}
