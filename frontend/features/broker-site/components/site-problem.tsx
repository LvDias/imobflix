import type { Problem } from "../api/read-site";
import { wrap } from "./site-frame";

const texts: Record<Problem | "missing", { title: string; text: string }> = {
  missing: {
    title: "Esta página não está disponível.",
    text: "O endereço pode ter mudado ou o site pode estar desligado.",
  },
  busy: { title: "Muitos acessos em pouco tempo.", text: "Espere um minuto e atualize a página." },
  down: { title: "O site está fora do ar por alguns minutos.", text: "Tente de novo daqui a pouco." },
};

export const problemTitle = (problem: Problem) => texts[problem].title;

export function SiteProblem({ problem }: { problem: Problem | "missing" }) {
  const { title, text } = texts[problem];
  return (
    <div className={`${wrap} grid gap-4 py-16`}>
      <h1>{title}</h1>
      <p>{text}</p>
    </div>
  );
}
