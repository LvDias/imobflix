import {
  Download,
  Eye,
  KeyRound,
  Landmark,
  LogIn,
  LogOut,
  Mail,
  Megaphone,
  ShieldCheck,
  Smartphone,
  TriangleAlert,
  UserRound,
  type LucideIcon,
} from "lucide-react";
import { brandName } from "@/lib/brand";
import type { SecurityEvent } from "../api/use-security-events";

type EventText = { icon: LucideIcon; title: string; detail?: string; highlight?: boolean };

export const eventTexts: Record<SecurityEvent["event"], EventText> = {
  session_started: { icon: LogIn, title: `Entrada no ${brandName}` },
  session_ended: { icon: LogOut, title: "Sessão encerrada" },
  all_sessions_ended: { icon: LogOut, title: "Todas as sessões encerradas" },
  session_ended_token_reused: {
    icon: TriangleAlert,
    title: "Sessão encerrada por segurança",
    detail:
      "Um código de acesso antigo foi usado de novo. Pode ter sido uma falha do navegador ou outra pessoa com uma cópia do seu acesso.",
    highlight: true,
  },
  password_changed: { icon: KeyRound, title: "Senha alterada", detail: "As outras sessões foram encerradas." },
  password_recovered: {
    icon: KeyRound,
    title: "Senha redefinida pelo link de recuperação",
    detail: "Todas as sessões foram encerradas.",
  },
  two_factor_enabled: { icon: ShieldCheck, title: "Verificação em duas etapas ativada" },
  two_factor_disabled: {
    icon: TriangleAlert,
    title: "Verificação em duas etapas desativada",
    detail: "Seu acesso ficou protegido só pela senha.",
    highlight: true,
  },
  recovery_code_used: { icon: KeyRound, title: "Código de recuperação usado", detail: "Ele não funciona de novo." },
  email_changed: { icon: Mail, title: "E-mail alterado" },
  phone_changed: { icon: Smartphone, title: "Celular alterado" },
  profile_changed: { icon: UserRound, title: "Perfil alterado" },
  bank_details_changed: { icon: Landmark, title: "Dados bancários ou Pix alterados" },
  profile_revealed: {
    icon: Eye,
    title: "Dado protegido do perfil exibido",
    detail: "Um dado que fica oculto no perfil foi aberto.",
  },
  marketing_consent_granted: { icon: Megaphone, title: "Novidades e ofertas autorizadas" },
  marketing_consent_withdrawn: { icon: Megaphone, title: "Autorização de novidades e ofertas retirada" },
  morning_email_turned_on: { icon: Mail, title: "E-mail da manhã ligado" },
  morning_email_turned_off: { icon: Mail, title: "E-mail da manhã desligado" },
  data_downloaded: { icon: Download, title: "Cópia dos seus dados baixada" },
};

// A page opened before a deploy may read an event it does not know yet.
export const otherEvent: EventText = { icon: ShieldCheck, title: "Outra atividade de segurança" };
