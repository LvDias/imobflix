import { Button } from "@/components/ui/button";

const listClass = "list-disc space-y-2 pl-5";

// People agreed to these words: changing any of them asks for the next assistantTextVersion, here and in the API.
export function AccountText() {
  return (
    <div className="space-y-4 text-sm">
      <p>
        <strong>O que é.</strong> A Ajuda com IA usa o Claude, da empresa Anthropic. A pessoa pergunta, e a resposta usa
        o que ela já pode ver nesta conta.
      </p>
      <div className="space-y-2">
        <p>
          <strong>O que é enviado para a Anthropic</strong>
        </p>
        <ul className={listClass}>
          <li>As perguntas, as mensagens anteriores da mesma conversa e os arquivos anexados, inteiros.</li>
          <li>
            O que for preciso para responder: nome, WhatsApp, e-mail, endereço, nascimento, estado civil, profissão,
            negócios, follow-ups, anotações e dados do financeiro.
          </li>
          <li>O financeiro pessoal só entra se você, titular, ligar, e só nas suas conversas.</li>
        </ul>
      </div>
      <p>
        <strong>O que não é enviado do cadastro.</strong> CPF, CNPJ, RG e dados bancários são escondidos antes do envio.
        Os arquivos guardados nos clientes não vão. Mas o que estiver escrito numa pergunta, numa anotação ou num arquivo
        anexado pode ir.
      </p>
      <p>
        <strong>Para onde vai.</strong> Para fora do Brasil. A Anthropic guarda uma cópia por pelo menos 30 dias e depois
        apaga, salvo investigação de segurança ou exigência da lei.
      </p>
      <p>
        <strong>Seus clientes.</strong> Os dados são dos seus clientes, e a conta responde por eles. Veja se eles precisam
        ser avisados.
      </p>
      <div className="space-y-2">
        <p>
          <strong>O que fica guardado aqui</strong>
        </p>
        <ul className={listClass}>
          <li>
            As conversas ficam até quem escreveu apagar, mesmo depois que os dados de um cliente forem apagados.
          </li>
          <li>Ninguém mais da conta lê as conversas de outra pessoa, nem você.</li>
          <li>
            Se a pessoa sair da conta, as conversas dela continuam guardadas e ninguém da conta consegue abrir nem apagar.
          </li>
          <li>
            Apagar aqui não apaga duas cópias: a da Anthropic, que segue o prazo dela, e a dos nossos backups, que fica
            até o backup ser apagado.
          </li>
        </ul>
      </div>
      <p>
        <strong>O que aparece na auditoria.</strong> Você e os administradores veem quais registros a IA consultou, por
        quem e quando, sem a pergunta nem a resposta. Consultas ao financeiro, só você vê. Vocês também veem que um
        arquivo foi enviado, por quem, quando, o tipo, o tamanho e de qual cliente, sem o nome nem o conteúdo.
      </p>
      <p>
        <strong>Se você desligar.</strong> Desligar impede novos envios a partir da próxima mensagem. Não apaga o que já
        foi enviado nem as conversas guardadas. Cada pessoa ainda pode apagar as suas e ler as que continuam disponíveis.
      </p>
      <p>
        <strong>A IA pode errar.</strong> Confira antes de usar. Ela não altera nada na conta.
      </p>
    </div>
  );
}

export function PersonText() {
  return (
    <ul className="space-y-4 text-sm">
      <li>
        <strong>O que vai para fora do Brasil.</strong> A Ajuda com IA usa o Claude, da Anthropic. Vão as perguntas, a
        conversa, os arquivos e os dados usados na resposta: nome, WhatsApp, e-mail, endereço, nascimento, estado civil,
        profissão, negócios, follow-ups, anotações e financeiro. A Anthropic guarda uma cópia por pelo menos 30 dias.
      </li>
      <li>
        <strong>O que é escondido antes do envio.</strong> CPF, CNPJ, RG e dados bancários do cadastro. Se estiverem
        escritos numa pergunta, num arquivo ou numa anotação, podem ir.
      </li>
      <li>
        <strong>Suas conversas.</strong> Ninguém mais da conta lê. Elas ficam guardadas até você apagar, mesmo depois que
        os dados de um cliente forem apagados. Apagar aqui não apaga a cópia da Anthropic nem a dos backups. Se você sair
        da conta, elas continuam guardadas, e ninguém da conta consegue abrir nem apagar.
      </li>
      <li>
        <strong>O que aparece na auditoria.</strong> O titular e os administradores veem quais registros a IA consultou
        para você e que você enviou um arquivo, com o tipo, o tamanho e o cliente. Não veem a pergunta, a resposta, nem o
        nome ou o conteúdo do arquivo. Consultas ao financeiro, só o titular vê.
      </li>
      <li>
        <strong>A IA pode errar.</strong> Confira antes de usar.
      </li>
    </ul>
  );
}

// The API asks for a version that this page was not built with.
export function TextToReload() {
  return (
    <>
      <p>O texto mudou. Leia de novo antes de aceitar.</p>
      <Button
        type="button"
        variant="outline"
        className="mt-2 h-11 text-foreground md:h-9"
        onClick={() => window.location.reload()}
      >
        Recarregar
      </Button>
    </>
  );
}
