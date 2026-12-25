import { Button } from "@/components/ui/button";

type WhatsappLinkProps = {
  // As the API gives it, with the country: "+5562999990000". Without one, WhatsApp asks for the conversation.
  phone?: string;
  text?: string;
  label?: string;
  name?: string;
} & Omit<React.ComponentProps<typeof Button>, "asChild" | "children">;

export function WhatsappLink({ phone = "", text, label = "Escrever no WhatsApp", name, ...button }: WhatsappLinkProps) {
  return (
    <Button asChild {...button}>
      <a
        href={`https://wa.me/${phone.replace(/\D/g, "")}${text ? `?text=${encodeURIComponent(text)}` : ""}`}
        target="_blank"
        rel="noopener noreferrer"
        aria-label={`${label}${name ? `: ${name}` : ""} (abre em nova aba)`}
      >
        {label}
      </a>
    </Button>
  );
}
