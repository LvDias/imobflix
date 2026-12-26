import Link from "next/link";
import { useCurrentUser } from "@/lib/session";
import { useProfile, type Profile } from "../api/use-profile";
import { isInactive, profilePath } from "./steps";

function creciOf({ public: { creci } }: Profile) {
  const { number, state, status, type } = creci;
  return number && state && type !== "intern" && !isInactive(status) ? `CRECI-${state} ${number}` : undefined;
}

// Who sends a text to a customer, and what to say to them before it goes. Undefined while it is read.
export function useSignature() {
  const { data: user } = useCurrentUser();
  const { data: profile, isPending } = useProfile();
  if (!user || isPending) return undefined;
  const creci = profile && creciOf(profile);
  const notices = [
    !profile && "Não foi possível ler o seu CRECI. O texto vai sem ele.",
    profile && !creci && (
      <>
        O texto vai sem o seu CRECI, porque não há um ativo no seu perfil.{" "}
        <Link href={`${profilePath}?etapa=creci`} className="underline underline-offset-4">
          Conferir CRECI
        </Link>
      </>
    ),
  ];
  return { signature: [profile?.public.professional_name || user.name, creci].filter(Boolean).join(", "), notices };
}
