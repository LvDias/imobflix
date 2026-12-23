import type { ReactNode } from "react";
import { Button } from "@/components/ui/button";

export const formatDays = (days: number) => (days === 1 ? "1\u00a0dia" : `${days}\u00a0dias`);

type Heading = "h2" | "h3";

function Section({ heading: Heading, title, children }: { heading: Heading; title: string; children: ReactNode }) {
  return (
    <section className="space-y-2">
      <Heading className="text-base font-semibold">{title}</Heading>
      <div className="space-y-2 text-sm">{children}</div>
    </section>
  );
}

const Items = ({ children }: { children: ReactNode }) => <ul className="list-disc space-y-2 pl-5">{children}</ul>;

// People agreed to these words: never edit a published version, add the next one to `versions`.
function VersionOne({ holdDays, heading }: { holdDays: number; heading: Heading }) {
  const deadline = formatDays(holdDays);
  return (
    <>
      <Section heading={heading} title="O que acontece com os clientes se você sair">
        <p>
          Ao cadastrar um cliente nesta imobiliária, você marca quem o trouxe. É isso que decide com quem ele fica, se
          você sair ou se a imobiliária remover você.
        </p>
        <Items>
          <li>
            <strong>&ldquo;Eu trouxe&rdquo;:</strong> o cliente vai com você para a sua conta individual, com o
            histórico que você registrou e os negócios, menos os fechados e os retidos.
          </li>
          <li>
            <strong>&ldquo;A imobiliária entregou&rdquo;</strong> (para administradores, &ldquo;A imobiliária&rdquo;):
            o cliente fica na imobiliária, com tudo.
          </li>
          <li>
            <strong>Mudar quem trouxe:</strong> só se você e a imobiliária aceitarem.
          </li>
        </Items>
      </Section>
      <Section heading={heading} title={`Negócios retidos: até ${deadline}`}>
        <Items>
          <li>
            Fica retido o negócio em que você registrou uma proposta ou que você pôs na etapa de documentação. O cliente
            fica junto, só para esse negócio.
          </li>
          <li>
            Também fica retido se, nos 30 dias antes de sair, você desfez isso, marcou o negócio como perdido ou o
            removeu.
          </li>
          <li>
            O prazo é de {deadline}, a contar do dia da saída. Se o negócio fechar nesse prazo, ele fica na imobiliária,
            e o seu cliente vai para você. Se não fechar, o seu cliente e o negócio vão para você.
          </li>
        </Items>
      </Section>
      <Section heading={heading} title="Dados que vão com o seu cliente">
        <Items>
          <li>
            <strong>Vão,</strong> se foi você quem registrou: CPF ou CNPJ, RG, endereço, data de nascimento, estado
            civil, profissão e os arquivos que você enviou.
          </li>
          <li>
            <strong>Ficam:</strong> desses dados, os que você não registrou; e também os contratos, os negócios fechados
            e as anotações do cadastro.
          </li>
          <li>De negócio fechado, ou que também tem cliente da imobiliária, vão só alguns documentos do seu cliente.</li>
          <li>Antes de sair, você vê a lista do que vai e do que fica.</li>
        </Items>
      </Section>
      <Section heading={heading} title="Quem vê o quê">
        <Items>
          <li>O titular e os administradores veem tudo o que você registra nesta imobiliária.</li>
          <li>A imobiliária nunca vê a sua conta individual.</li>
          <li>
            Quem tem acesso a clientes na sua conta individual verá os que chegarem. CPF, RG e arquivos, só o titular, os
            administradores e os corretores dessa conta.
          </li>
        </Items>
      </Section>
    </>
  );
}

const versions: Record<number, typeof VersionOne | undefined> = { 1: VersionOne };

// The only version this page asks anyone to accept. The API refuses it once it asks for another one.
export const ruleTextVersion = 1;

export function AgencyRuleText({
  version,
  holdDays,
  heading = "h2",
}: {
  version: number;
  holdDays: number;
  heading?: Heading;
}) {
  const Text = versions[version];
  if (!Text) {
    return (
      <div className="space-y-3 text-sm">
        <p>Recarregue a página para ler esta versão da regra.</p>
        <Button type="button" variant="outline" className="h-11" onClick={() => window.location.reload()}>
          Recarregar
        </Button>
      </div>
    );
  }
  return (
    <div className="space-y-6">
      <Text holdDays={holdDays} heading={heading} />
    </div>
  );
}
