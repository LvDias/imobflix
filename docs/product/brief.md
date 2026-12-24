# Imobflix — product brief

Source of truth for scope, rules and phases, written by Luan in pt-BR. Agents read the sections their task names. Decisions taken after this brief live in `docs/delivery/decisions.md` and override it.

---

# Prompt para o Maestro: CRM para corretor de imóveis

Você é o Maestro deste projeto. Coordene os agentes para construir, do zero e em fases, um CRM para corretores de imóveis com quatro áreas: **clientes**, **financeiro**, **imóveis** e **publicação em portais**. O sistema também oferece um **servidor MCP**, para o corretor usar Claude, ChatGPT, Muse e Gemini com os próprios dados, e uma **extensão de navegador**, que ajuda a publicar os anúncios no computador dele. Depois do CRM pronto, ele ganha um **marketplace público de imóveis**.

**Repositório de push:** `https://github.com/LvDias/imobflix.git`. É o único repositório do projeto. **Não consulte, clone nem copie código de outros sistemas do Luan:** tudo o que você precisa sobre o padrão está neste documento. **Ele precisa estar privado antes do primeiro push.** Confira; se estiver público, trabalhe localmente e peça ao Luan para mudar. Depois do commit inicial, tudo entra por branch e PR.

O nome do projeto é **Imobflix**, o mesmo do repositório. Mantenha o nome da marca em um único lugar por aplicação.

---

## 1. Como trabalhar

1. Leia este documento inteiro antes de criar qualquer arquivo.
2. Comece pela Fase 0 (seção 12). Só passe de fase quando os critérios de aceite dela estiverem cumpridos e o Luan der o GO.
3. Antes de cada fase, o `product-owner` transforma a parte correspondente deste documento em specs com critérios de aceite numerados. Dúvidas vão ao Luan em uma única mensagem, cada uma com a sua recomendação.
4. Decisão reversível: decida, registre em `docs/delivery/decisions.md` e avise no resumo. Pergunte antes de apagar dados, publicar algo para fora, contratar serviço pago ou mudar uma regra de negócio.
5. O que está marcado **[confirmar]** depende de um terceiro e pode ter mudado. Verifique na documentação oficial antes de implementar.

**Idioma:** converse em português do Brasil. Código, identificadores, commits e docs em inglês. Tudo o que o usuário do sistema lê (telas, erros, e-mails, URLs) em pt-BR.

---

## 2. Padrão de código

Este é o padrão do Luan. A Fase 0 o transforma nos `CLAUDE.md` e em `docs/`, e todos os agentes o seguem. O projeto começa pequeno: sem camada, campo, módulo ou abstração "para o futuro".

### Regras de código que não se negociam

- Mudança mínima: faça o que foi pedido e nada além.
- Sem comentários dentro do código.
- Rust: sem `unwrap()` e `expect()` fora de testes, `unsafe_code = "forbid"`, clippy com `-D warnings`.
- TypeScript: `strict`, sem `any`, sem `!` fora de testes, exports nomeados, arquivos em kebab-case.
- Um `CLAUDE.md` curto por pasta (até uns 8 KB), funcionando como índice. As regras detalhadas ficam em `docs/`, um assunto por arquivo.
- Quem escreve não aprova o próprio trabalho.

### Exemplo de usecase

Um arquivo por usecase, sempre neste formato:

```rust
pub struct GetPropertyRequest {
    pub id: Uuid,
}

pub struct GetPropertyResponse {
    pub data: Property,
}

pub struct GetPropertyUseCase {
    property_repository: Arc<dyn PropertyRepository>,
}

impl GetPropertyUseCase {
    pub fn new(property_repository: Arc<dyn PropertyRepository>) -> Self {
        Self { property_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPropertyRequest,
    ) -> Result<GetPropertyResponse, UseCaseError> {
        actor.require("property:read")?;

        let property = self
            .property_repository
            .find_by_id(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("property"))?;

        Ok(GetPropertyResponse { data: property })
    }
}
```

- `register`, `update` e `remove` devolvem a entidade em `data`. `list` devolve `data` e `meta` (`page`, `per_page`, `total`).
- A permissão é a primeira verificação. Quem chama vem no `Actor`, nunca no `Request`.
- O usecase entrega ao repositório a mudança, a auditoria e os eventos juntos, e tudo é gravado na mesma transação.

### Erros

Os tipos ficam só no `shared_kernel`, com `thiserror`. A API responde `{ "error": { "code", "message", "field" } }`, com `message` em pt-BR e `code` em inglês.

| Erro | HTTP |
|---|---|
| Campo inválido ou regra de negócio quebrada | 422 |
| Sem login | 401 |
| Sem permissão | 403 |
| Não existe nesta conta | 404 |
| Conflito ou versão desatualizada | 409 |
| Limite atingido | 429 |
| Serviço externo falhou | 502 |

### Validação antes de concluir

- Backend: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` e OpenAPI regenerado.
- Frontend e extensão: `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`.

---

## 3. Stack

| Camada | Tecnologia |
|---|---|
| Frontend | Next.js (App Router), TypeScript, Tailwind, shadcn/ui, React Hook Form, Zod, TanStack Query, TanStack Table, nuqs, date-fns, sonner, Recharts (via shadcn) |
| Contrato da API | OpenAPI gerado no backend com `utoipa`; no frontend, `openapi-typescript` e `openapi-fetch` |
| Backend | Rust, Axum, Tokio, Serde, Reqwest, sqlx, thiserror, tracing, `rust_decimal` para taxas |
| Banco | PostgreSQL |
| Arquivos | RustFS, pela API compatível com S3 |
| MCP | `rmcp`, o SDK oficial em Rust |
| Extensão | Manifest V3, TypeScript, React, Vite |
| Testes | `cargo test`, Vitest, Testing Library, MSW, Playwright com axe |
| Deploy | Docker multi-stage, Compose, EasyPanel |

- Use as versões estáveis mais recentes na criação e fixe nos lockfiles. Confira a documentação da versão instalada em vez de confiar na memória.
- **Redis: não entra agora.** Fila, outbox, limites de tentativa e agendamentos ficam no Postgres. Proponha Redis em um ADR só quando houver um problema medido, ou mais de uma instância da API que precise compartilhar limites.
- **RustFS:** fixe uma versão `1.x` estável, nunca `latest` nem alpha (versões alpha tiveram uma falha crítica em uploads pré-assinados, CVE-2026-27607). Bucket privado, console desligado em produção e backup diário fora do servidor.
- Dependência nova só com motivo escrito.

---

## 4. Backend: DDD com Clean Architecture

Monólito modular em um workspace Cargo. Cada módulo de negócio é um crate.

```
imobflix/
├── CLAUDE.md
├── .claude/agents/ · .claude/skills/
├── backend/
│   ├── app/                 # binário: wiring, middleware, dispatcher do outbox, adapters, jobs
│   ├── mcp/                 # binário: servidor MCP, fala com a API só por HTTP
│   └── crates/
│       ├── shared_kernel/   # Actor, erros, paginação, eventos, outbox, storage, value objects
│       └── auth · party · customers · properties · referrals · publishing · marketplace · billing · finance · notification · audit
├── frontend/
├── extension/
├── deploy/
└── docs/                    # adr, product, delivery, ops
```

Dentro de cada módulo:

```
src/
├── lib.rs                   # exporta só o que o app usa
├── enterprise/
│   ├── entities/
│   └── value_objects/
├── application/
│   ├── repositories/{traits,fakes}/
│   ├── gateways/ · ports/ · queries/
│   └── usecases/<entity>/   # get.rs, list.rs, register.rs, update.rs, remove.rs
└── infra/
    └── database/ · http/ · events/ · gateways/ · jobs/
```

**Regras das camadas**

- `enterprise` é Rust puro: não importa `sqlx`, `axum`, `tokio` nem `serde`. Entidades têm campos privados, getters, `new(...)` que valida e `restore(...)` que reconstrói do banco.
- `application` depende só de `enterprise` e `shared_kernel`. Repositórios, ports e gateways são traits `#[async_trait]` injetadas como `Arc<dyn Trait>`, cada uma com um fake em memória.
- `infra` implementa as traits. Handler não tem regra de negócio.
- Um arquivo por usecase, nesta ordem: `Request`, `Response { data }`, `UseCase` com `new` e `handle(&actor, request)`, e testes com fakes.
- Um módulo nunca depende de outro. Escrita entre módulos passa por **eventos** (outbox transacional, consumo idempotente). Leitura passa por **ports**, implementadas no `app`.
- Cada módulo é dono do seu schema no Postgres (`finance.entries`) e das suas migrations. Sem foreign key e sem `JOIN` entre módulos.

**Convenções de dados**

- IDs em UUID v7. Datas em `TIMESTAMPTZ`. Datas de negócio calculadas em `America/Sao_Paulo`.
- Dinheiro em centavos (`i64`), nunca float. Percentuais em decimal.
- `remove` é exclusão lógica. Unicidade usa índice parcial `WHERE deleted_at IS NULL`.
- Toda lista é paginada, com ordem determinística.
- Toda alteração gera registro de auditoria: quem, quando, por onde (tela, MCP, extensão, importação) e o que mudou.

### Isolamento entre contas

O sistema atende vários corretores. Cada conta é um **`Workspace`**, com membros e papéis (`owner`, `admin`, `broker`, `finance`, `assistant`). Toda consulta filtra pelo `workspace_id` do `Actor`. Cada módulo tem testes que provam que uma conta não lê nem altera dados de outra. O acesso ao financeiro é uma permissão separada: quem cuida de anúncios não vê finanças nem documentos de clientes.

---

## 5. Autenticação

- Cadastro com nome, e-mail, telefone e senha. Senha com Argon2id.
- **Verificação de e-mail e de telefone obrigatória** antes do primeiro acesso. São dois códigos diferentes, um por canal, na mesma etapa do cadastro: 6 dígitos, uso único, 10 minutos, com limite de envios e de tentativas. Guarde só o HMAC de cada código. A conta só é liberada com os dois confirmados, e quem parou no meio continua de onde estava.
- **Telefone:** celular guardado em formato E.164. O código vai pelo **WhatsApp** (modelo de autenticação da API oficial), com **SMS** como alternativa quando o usuário pedir ou o envio falhar. O envio fica atrás de um gateway, com um fake para desenvolvimento e testes. Contratar o provedor depende do GO do Luan.
- **Contra abuso de envio:** só DDI 55 no início, intervalo entre reenvios, limite por número, por IP e por dia, e um teto diário de gasto com alerta.
- Trocar o e-mail ou o telefone exige a senha e a verificação do novo; o antigo continua valendo até lá e recebe um aviso por e-mail. O telefone não serve como 2FA nem para recuperar a senha, porque o número pode ser clonado ou mudar de dono.
- **Contra contas repetidas:** e-mail único já normalizado (minúsculas; no Gmail, ignore pontos e o que vem depois de `+`), telefone verificado único, bloqueio de domínios descartáveis e limite de cadastros por IP. O CPF ou CNPJ do titular é único entre as contas e pedido na criação do `Workspace`. A resposta do cadastro nunca revela que um e-mail ou telefone já existe.
- **Perfil do corretor completo.** O cadastro inicial só tem o necessário para criar e verificar a conta. Logo depois, um passo a passo pede o máximo de dados, com progresso salvo: CPF ou CNPJ, nome completo e nome profissional, nascimento, foto, **CRECI (número, UF, tipo e situação)** com foto da carteira, imobiliária e cargo, endereço, telefones, site e redes sociais, cidades e bairros de atuação, especialidades, apresentação, idiomas, experiência, dados bancários e chave Pix.
  - Obrigatórios para publicar imóveis: documento, CRECI, foto, endereço e área de atuação. Os demais aparecem como pendência, sem travar o uso do CRM.
  - Separe o que é público (nome profissional, foto, CRECI, apresentação, área de atuação) do que é privado. Documento, endereço e dados bancários nunca aparecem fora da conta, e o formulário diz para que serve cada dado sensível.
- **JWT de acesso** curto (15 minutos), assinado com chave assimétrica, com `kid` para rotação. **Refresh token** opaco, com hash no banco, rotação a cada uso e revogação de toda a família se um token antigo reaparecer.
- Os dois tokens ficam em cookies `HttpOnly`, `Secure`, `SameSite=Lax`, com proteção contra CSRF nas escritas. Nunca em `localStorage`.
- **2FA opcional por TOTP:** o usuário ativa em Segurança, confirma com um código e recebe 10 códigos de recuperação de uso único. O segredo fica cifrado no banco. Desativar exige senha e código.
- Tela de sessões ativas, com encerrar uma ou todas. Trocar a senha derruba as demais sessões. Recuperação de senha não pula o 2FA.

---

## 6. Módulo `customers`: clientes e negócios

### O que existe hoje

Uma planilha com 36 colunas, em que cada linha mistura a pessoa e a compra:

`ID · Prop1 (nome, sobrenome, código do país, WhatsApp, e-mail, nascimento, idade, CPF/CNPJ, RG, estado civil) · endereço, bairro, cidade, estado, CEP · profissão · Prop2 (nome completo, WhatsApp, e-mail, CPF/CNPJ, RG, nascimento, profissão) · perfil do cliente · origem · primeiro contato · data da compra · prazo (dias) · produto · em qual fase · residencial/comercial · tipo · preço · honorários · contrato (link)`

### Modelo novo

| Entidade | Para quê |
|---|---|
| `Contact` | a pessoa ou empresa, uma única vez: documentos, contatos, endereço, profissão, estado civil, tags |
| `Lead` | o interesse antes do negócio: origem, UTM, campanha, imóvel de interesse, entrada disponível, parcela desejada |
| `Deal` | o negócio: imóvel ou empreendimento, planta, valor, honorários (valor e percentual), datas, etapa, motivo de perda |
| `DealParty` | quem participa: `buyer`, `co_buyer`, `seller`, com quantas pessoas precisar |
| `Activity` | ligação, mensagem, visita, proposta, nota |
| `FollowUp` | próxima ação, com data e responsável |
| `ContactDocument` | contrato, RG, comprovantes, no RustFS |
| `DealChecklist` | lista de tarefas dentro do cartão do negócio |

- Etapas iniciais do funil: **Novo, Em contato, Visita, Proposta, Documentação, Fechado, Perdido**. Cada conta pode criar, renomear e reordenar as intermediárias. Novo, Fechado e Perdido são fixas, porque o sistema depende delas.
- **Uma pessoa, um cadastro**, com quantas compras tiver. Um negócio aceita quantos proprietários precisar, cada um com o próprio `Contact`.
- **Dados do cliente:** no primeiro contato, só nome e WhatsApp são obrigatórios. CPF ou CNPJ, RG e endereço de cada comprador são exigidos apenas para fechar o negócio, e a ficha mostra o que falta desde a etapa Documentação.
- Perfis: comprador, vendedor, investidor. Origens vistas hoje: orgânico, anúncio, recompra, ação, lista da imobiliária.
- Idade e prazo em dias são **calculados**, nunca digitados.
- O percentual de honorários varia por negócio (hoje, entre cerca de 0,7% e 2,6%). Guarde o valor combinado; não fixe uma taxa.
- Ao marcar o negócio como **Fechado**, publique um evento. O `finance` cria a comissão a receber, que o usuário revisa e pode parcelar.
- **Quadro no estilo do Trello**, a tela principal dos negócios. Cada etapa é uma coluna e cada negócio é um cartão, que se arrasta entre colunas e dentro delas.
  - O cartão mostra cliente, imóvel, valor, etiquetas coloridas, próxima ação e responsável, com destaque para o que está atrasado ou parado.
  - Aberto, o cartão traz descrição, checklist, comentários, anexos, data, responsáveis e o histórico de mudanças.
  - Criação rápida no topo da coluna, com nome e WhatsApp. Filtros por responsável, etiqueta, origem e imóvel.
  - Soltar em Fechado ou Perdido abre uma confirmação: dados e honorários em um caso, motivo no outro.
  - A ordem fica salva. Se outra pessoa mover o mesmo cartão, o sistema mostra a versão atual em vez de sobrescrever.
  - Mover também funciona pelo teclado e, no celular, por um menu "Mover para".
- Outras telas: lista com filtros, ficha do contato com linha do tempo, agenda de follow-ups e aniversários.
- Formulários públicos do site ("Quero comprar" e "Quero vender") criam leads por um endpoint com chave própria, limite de uso e registro do consentimento.

---

## 7. Módulo `finance`: financeiro

### O que existe hoje

Duas planilhas quase iguais, uma da **empresa (PJ)** e uma **pessoal (PF)**, com as abas Resumo, Gráficos, Lançamentos, Fluxo de Caixa, Metas e Reserva, Cartões, Dívidas de Cartão, Bens e Patrimônio, Empréstimos, Listas e Avisos. A PJ tem também Conciliação PJ × PF.

Colunas de Lançamentos: `data · descrição · categoria · subcategoria · grupo (auto) · periodicidade · tipo/forma · cartão · valor · status · mês (auto) · ano (auto) · observação`.

### Modelo novo

| Entidade | Para quê |
|---|---|
| `Book` | um livro financeiro (`business` ou `personal`); uma conta pode ter vários, com permissão por livro |
| `Account` · `Card` | conta bancária; cartão com limite, fechamento e vencimento |
| `Category` · `Subcategory` | editáveis, cada categoria ligada a um grupo; uma subcategoria pode valer para todas |
| `Entry` | o lançamento |
| `Transfer` | movimento entre livros; gera os dois lados juntos |
| `RecurringCharge` | cobrança recorrente com aviso |
| `Budget` · `ReserveGoal` | meta mensal por categoria; meta de reserva em meses |
| `CardDebt` · `Loan` · `Asset` | dívida de cartão, empréstimo, bem |

### Regras a preservar

1. Valor sempre positivo. O **grupo** da categoria define o sentido: `income`, `expense`, `investment`, `contribution` (aporte), `withdrawal` (retirada).
2. Status: Efetivado, Aguardando, Cancelado. Cancelado não entra em conta nenhuma.
3. **Resultado = receitas − gastos.** Aportes, retiradas e investimentos ficam fora do resultado.
4. **Saldo do mês = receitas − gastos − investimentos + aportes − retiradas.** O acumulado parte do saldo inicial do ano.
5. Pró-labore é gasto (Pessoas), não retirada.
6. Gasto da empresa pago com dinheiro pessoal: um gasto **e** um aporte do sócio, criados juntos em uma única ação.
7. Limite usado do cartão = lançamentos no cartão com status Aguardando. Pagar a fatura efetiva esses lançamentos sem criar um gasto duplicado.
8. Metas: "Atenção" a partir de 80%, "Estourou" acima de 100%.
9. Reserva atual = investimentos de baixo risco efetivados. Meta padrão: 6 meses de gastos.
10. Saldo devedor do empréstimo = valor presente das parcelas restantes pela taxa mensal; sem taxa, soma simples.
11. Dívidas de cartão: ordem de quitação pela maior taxa, com prazo, juros totais e economia com pagamento extra.
12. Patrimônio líquido = bens + investimentos acumulados − dívidas.

### Conciliação PJ × PF

A retirada da PJ e a entrada na PF são **um `Transfer` só**. A tela de conciliação continua existindo para dados importados e lançamentos sem par.

### Avisos de cobrança

- Campos: cobrança, forma, dia do aviso, dia do vencimento, valor de referência, ativa, avisar, frequência, mês (se anual), responsável, categoria, subcategoria, pago até.
- O sistema calcula próximo vencimento, próximo aviso, parcelas e total em atraso, e a situação: **Em dia, Avisar ou Atrasado**.
- Avise todo dia enquanto estiver em Avisar ou Atrasado. Ao registrar o pagamento, passe ao próximo ciclo.
- Cobrança desativada **continua somando atraso** e aparece em um total separado, marcada como desativada. Ela não gera avisos. Para parar a soma, o usuário encerra a cobrança.
- Um assistente conectado por MCP lê os avisos e registra o pagamento pela mesma regra da tela.

### Categorias iniciais

**PJ.** Receita: Vendas diretas, Vendas por parceiros, Conteúdo e mídia, Patrocínios e parcerias, Outras receitas. Gasto: Marketing, Pessoas, Produção, Logística, Ferramentas e infraestrutura, Administrativo, Governo, Projetos e P&D. Aportes dos sócios. Retiradas dos sócios. Investimento: Alto, Médio e Baixo risco.

**PF.** Receita: Trabalho, Outras receitas, Outras vendas. Gasto: Essencial, Segurança, Oportunidade, Supérfluo, Amortização, Empresa. Investimento: Alto, Médio e Baixo risco.

São modelos sugeridos na criação do livro. Categorias pessoais específicas da planilha entram só naquela conta.

**Telas:** resumo do mês e do ano, lançamentos com entrada rápida, fluxo de caixa de 12 meses, cartões e faturas, avisos, metas, dívidas, patrimônio e conciliação. Importação de extrato em OFX e CSV, com prévia e detecção de duplicados.

---

## 8. Módulo `properties`: imóveis

### O que existe hoje

Uma planilha por categoria (Apartamentos, Casas, Pontos Comerciais), com até 178 colunas, que mistura dados do imóvel, SEO, UTM, textos de anúncio e indicadores. As plantas ocupam colunas numeradas de 1 a 6. O site é WordPress, com um tipo de post por categoria. Os arquivos ficam no Google Drive: categoria → lote (`L0`, `L1`, `L2`, `BACKLOG`) → empreendimento → plantas, perspectivas, vídeos, documentos e thumbs.

### Modelo novo

| Entidade | Para quê |
|---|---|
| `Developer` | incorporadora ou construtora |
| `Development` | empreendimento: endereço, status, entrega, diferenciais, registro de incorporação |
| `FloorPlan` | planta: área, quartos, suítes, preço, entrada, parcela, disponibilidade, 3 diferenciais, descrição; sem limite de 6 |
| `Property` | imóvel avulso ou unidade: revenda, casa, fazenda, lote, sala |
| `ListingAuthorization` | contrato ou autorização escrita para anunciar: quem autorizou, validade, exclusividade, arquivo |
| `Media` | foto, planta, vídeo, book, documento; com ordem, capa, legenda e origem |
| `MarketingCopy` | textos por canal, versionados: título, meta descrição, conteúdo, variações de anúncio |

- **Categorias:** apartamento, studio, flat, loft, cobertura, casa, sobrado, casa em condomínio, sala, loja, laje, ponto comercial, lote, terreno, chácara, sítio, fazenda. Campos por categoria: fazenda usa hectares; ponto comercial usa salas, pavimentos e banheiro privativo.
- **Listas editáveis:** bairro/setor, oportunidade (Lançamento, Alto padrão, Aceita Airbnb, Mobiliado, Para investidores), status da obra (Na planta, Pronto), disponibilidade (Disponível, Poucas unidades, Indisponível).
- **Outros campos atuais:** três pontos de referência, metragem mínima e máxima, vídeo do YouTube, FAQ com 5 perguntas (endereço, tamanhos, entrega, lazer, preço).
- **Um dado, um lugar.** "596 mil", "65 a 116 m²" e as respostas do FAQ são gerados dos campos.
- **Preço, entrada e parcela ficam só em campos próprios**, fora do texto do anúncio, porque mudam. O sistema avisa quando alguém os escreve no texto.
- **Data de entrega:** vale a do campo. Se o texto trouxer outra, na importação ou na edição, o sistema mostra um aviso para revisão.
- Mudança de preço guarda histórico.
- **Produção de conteúdo** é um quadro separado: Backlog, Na fila, Pesquisa, Produção, Revisão, Criativos, SEO, Publicado, com "Corrigir" como marcação. As etapas de anúncio pago ([T] Teste, [S] Segmentação, [V] Validação, [E] Escala) são outro campo, por canal.
- **UTM e indicadores** por imóvel e canal: links gerados pelo sistema, investimento, conversões e retorno.
- Upload de várias fotos com reordenação e progresso por arquivo.
- **Otimização de imagens.** Toda foto enviada, inclusive de perfil, passa por um job no backend, sem travar a tela:
  - guarda o original privado e gera versões **WebP** em 320, 640, 1024 e 1920 px de largura, sem ampliar foto pequena, com qualidade inicial 80;
  - corrige a rotação e remove os metadados, inclusive a localização;
  - telas do CRM, portal do afiliado e marketplace usam só WebP, com `srcset`, tamanho reservado e carregamento sob demanda, menos na foto principal;
  - **portais externos recebem JPG**, gerado a partir do original no tamanho e no peso que cada um aceita, porque o feed do ZAP, Viva Real e OLX exige JPG. O site próprio recebe WebP;
  - aceita JPG, PNG, WebP e HEIC (formato do iPhone), com limite de peso e de dimensões. Plantas e imagens com texto usam qualidade maior, para continuarem legíveis;
  - se a conversão falhar, o original é preservado, a foto aparece com erro e dá para tentar de novo. Reprocessar não duplica arquivos.
  - confira se a biblioteca escolhida faz WebP **com perda**: o codificador próprio do crate `image` só fazia sem perda **[confirmar]**.

### Módulo `referrals`: afiliados

Quem indica clientes para os imóveis acompanha se a indicação virou cliente e em que etapa ela está.

| Entidade | Para quê |
|---|---|
| `Affiliate` | quem indica, com acesso próprio; pode indicar para mais de um corretor |
| `AffiliateLink` | link e QR code por imóvel, ou geral do corretor |
| `Referral` | a indicação: afiliado, imóvel, lead, negócio, origem (link ou manual), data e situação |
| `CommissionRule` | quanto o afiliado recebe: valor fixo ou percentual dos honorários do corretor; padrão da conta, com exceção por imóvel ou por afiliado |
| `AffiliateCommission` | a comissão de uma venda: valor, regra aplicada, vencimento, situação e comprovante |

**Fluxo**

1. O corretor convida o afiliado por e-mail e escolhe quais imóveis ele pode indicar. O afiliado verifica o e-mail e o telefone, como em qualquer cadastro, e aceita os termos.
2. O afiliado compartilha o link do imóvel ou cadastra a indicação à mão, declarando que a pessoa autorizou o contato.
3. O lead entra no `customers` já ligado ao afiliado e ao imóvel. O corretor vê a origem na ficha.
4. Quando o negócio muda de etapa, um evento atualiza a indicação, e o afiliado é avisado.

**O que o afiliado vê**, em um portal separado (`/afiliado`), pensado primeiro para o celular:

- os imóveis que pode indicar, com link, QR code, fotos e texto prontos;
- cliques, indicações recebidas, em andamento, fechadas e que não avançaram;
- cada indicação com imóvel, data, etapa atual e histórico das etapas;
- as próprias comissões: valor, vencimento, situação e comprovante.

**Comissão do afiliado**

1. A regra vigente fica gravada na indicação quando ela chega. Mudar a regra depois não altera indicações antigas.
2. Quando o corretor confirma a venda (negócio **Fechado**), o sistema calcula a comissão uma única vez e a deixa **A pagar**, com vencimento. O corretor revisa valor e data antes de confirmar.
3. Nesse momento, **quem vendeu e quem indicou recebem uma notificação** na tela e por e-mail. O corretor vê quanto pagar, a quem e até quando. O afiliado vê quanto vai receber e a data prevista.
4. O `finance` cria a conta a pagar no livro da empresa, ligada à comissão, e ela entra nos avisos de cobrança.
5. O corretor paga por fora, com a chave Pix cadastrada pelo afiliado, e marca como **Paga**, com comprovante. **Os dois recebem a segunda notificação**, confirmando o pagamento.
6. Se a venda for desfeita, a comissão ainda não paga é cancelada e os dois são avisados. Se já foi paga, o sistema abre uma pendência para o corretor resolver, sem estorno automático.

- Situações: A pagar, Paga, Atrasada, Cancelada.
- O sistema calcula, registra e avisa. **Não movimenta dinheiro.** O texto do aviso de venda diz "comissão a receber", nunca "pagamento realizado".
- Notificações saem pelo outbox, sem perda nem repetição, e nunca citam o nome completo do cliente.
- O cadastro do afiliado tem CPF ou CNPJ, chave Pix e CRECI, quando houver. O corretor vê um alerta ao definir comissão para quem não tem CRECI. O Decreto 81.871/78 (art. 38, III) proíbe facilitar o exercício da profissão a não inscritos. **[confirmar]** com o CRECI-GO como remunerar indicação antes de liberar em produção.

**Regras**

- As etapas mostradas são simplificadas: Recebida, Em contato, Visita, Proposta, Documentação, Fechado, Não avançou. Cada etapa interna do funil aponta para uma delas, mesmo quando o corretor edita o funil.
- O afiliado vê **somente as próprias indicações**, com o cliente identificado pelo primeiro nome e a inicial do sobrenome. Nunca vê telefone, e-mail, documentos, preço da venda, honorários do corretor, notas, motivo da perda nem outros clientes. Nas indicações manuais, continua vendo só o que ele mesmo digitou.
- **Quem fica com a indicação é o corretor que define**, como na janela de atribuição dos anúncios do Facebook. Há um padrão da conta, com exceção por imóvel:
  - **Prazo:** 7, 30, 60 ou 90 dias, ou outro número. Conta do clique no link até a pessoa deixar o contato. Depois que o contato chega dentro do prazo, a indicação continua com o afiliado até o fim do negócio.
  - **Quem vale:** o **primeiro** ou o **último** afiliado que indicou dentro do prazo. No último, uma indicação nova substitui a anterior só até o negócio chegar em Proposta.
  - A tela já vem com 90 dias e primeiro afiliado, explica o efeito com um exemplo e pede que o corretor confirme antes de convidar alguém.
  - O afiliado vê a regra ao aceitar o convite e no portal. Mudar a regra só vale para cliques e indicações novos.
- Uma indicação tem um único afiliado. Se a pessoa já era contato do corretor, a indicação aparece como "Já era cliente". A resposta do formulário público nunca revela isso.
- O corretor pode corrigir a atribuição, com motivo e auditoria. Autoindicação e indicações repetidas são sinalizadas.
- Desativar um afiliado encerra os links e o acesso, sem apagar o histórico.
- Comissão, chave Pix e comprovantes seguem a trilha **Full**. A chave Pix fica cifrada e não sai pelo MCP.
- Testes provam que um afiliado não acessa dados de outro nem nenhuma rota do CRM.

---

## 9. Módulo `publishing`: publicação nos portais

### Princípio

Um anúncio é cadastrado **uma vez**. Cada portal é um **canal**, e cada canal usa o melhor caminho disponível, nesta ordem:

1. **API oficial**
2. **Feed XML** que o portal lê de uma URL nossa
3. **Extensão assistida**, quando não existe caminho oficial **ou quando o corretor não tem o plano que libera a integração**

A extensão cobre **todos os portais em que for viável**, não só o Facebook. Em cada conta, o corretor escolhe um único caminho por canal, para o mesmo imóvel não sair duas vezes no mesmo portal.

| Canal | Caminho | Observação |
|---|---|---|
| Site próprio (WordPress) | API REST | mantém os tipos de post e os slugs atuais; cria como rascunho |
| ZAP, Viva Real e OLX | feed VRSync | exige plano; mínimo de 5 fotos, JPG de até 7 MB, CEP obrigatório ([docs](https://developers.grupozap.com/feeds/vrsync/elements/listing.html)) |
| OLX direto | API `autoupload` | exige plano profissional com integração; até 20 fotos; use só se o feed não atender ([docs](https://developers.olx.com.br/anuncio/api/import.html)) |
| Mercado Livre | API oficial | requisitos e pacotes **[confirmar]** ([docs](https://developers.mercadolivre.com.br/pt-br/introducao-guia-de-imoveis)) |
| Imovelweb, Wimoveis, Casa Mineira | feed OpenNavent | **[confirmar]** acesso com o portal |
| 62imóveis (Goiás) | integração de CRM | só anunciante com CRECI ativo; formato **[confirmar]** ([site](https://anuncie.portal62imoveis.com.br/)) |
| Chaves na Mão, DF Imóveis, 123i, Lugar Certo, Netimóveis e outros | feed XML | um adapter por formato **[confirmar]** |
| Facebook Marketplace | extensão assistida | a Meta só distribui anúncios por [parceiros aprovados](https://developers.facebook.com/docs/marketplace/partnerships/) |
| Viva Local, Imóvel Brasil e outros gratuitos | extensão assistida | **[confirmar]** um a um |

Cada canal é um adapter atrás de uma trait comum (`validate`, `publish`, `update`, `unpublish`, `status`). Um canal novo não muda o domínio.

**Ordem de entrega:** site próprio e feed VRSync na Fase 6; extensão em ondas na Fase 7; os demais feeds e APIs na Fase 8.

### Regras antes de publicar

O sistema **bloqueia** a publicação e explica o que falta quando não houver:

- número do **CRECI** no anúncio;
- **autorização escrita** vigente para anunciar o imóvel;
- **número do registro da incorporação ou do loteamento** no Registro de Imóveis, nos casos exigidos, como nos lançamentos;
- os campos e as fotos que o canal exige.

As três primeiras vêm do [Decreto 81.871/78](https://www.planalto.gov.br/ccivil_03/decreto/antigos/d81871.htm) (arts. 4º, 5º e 38). O registro de incorporação não tem coluna na planilha atual, então precisa de campo próprio e aparece como pendência quando faltar.

### Ciclo do anúncio

`Rascunho → Pronto → Na fila → Publicado → Desatualizado → Pausado → Removido`, mais `Com erro`. Guarde a URL, o ID externo, a data, a validade e o motivo do erro. Mudar preço ou foto marca os canais como Desatualizado. Vender o imóvel abre a retirada em todos.

### Extensão de navegador (`extension/`)

Roda no Chrome e no Edge do corretor, com a sessão que **ele** já abriu em cada site.

**Fluxo**

1. O corretor conecta a extensão ao CRM com um código de uso único. Ela recebe um token próprio, limitado a publicação e revogável na tela.
2. O painel lateral mostra a fila de anúncios prontos.
3. Ao escolher um, a extensão abre a página de criação, preenche os campos e anexa as fotos.
4. **O corretor revisa e clica em Publicar.** A extensão nunca clica por ele.
5. Ela detecta a URL do anúncio criado e atualiza o CRM. Se não detectar, pede o link.
6. O mesmo fluxo atende editar, renovar e remover.

**Portais atendidos**

É **uma extensão só, com um adapter por portal**. Não crie uma extensão por portal: a [Chrome Web Store](https://developer.chrome.com/docs/webstore/program-policies/policies) proíbe várias extensões com função repetida, e o corretor teria de instalar e conectar cada uma.

| Onda | Portais |
|---|---|
| 1 | Facebook Marketplace, OLX |
| 2 | ZAP e Viva Real (painel do anunciante), 62imóveis, Mercado Livre |
| 3 | Imovelweb, Wimoveis, Casa Mineira, Chaves na Mão, DF Imóveis |
| 4 | Netimóveis, Lugar Certo, 123i, Viva Local, Imóvel Brasil |

Antes de cada adapter, faça uma verificação curta e registre em `docs/product/channels/<portal>.md`: se o corretor consegue anunciar pelo navegador, com qual plano, quais campos e limites de foto, e o que os termos do portal dizem sobre automação. O adapter só é construído se for viável. Se não for, registre o motivo, avise o Luan e siga para o próximo. Trovit e Nuroa ficam fora, porque são agregadores e não recebem anúncio direto.

**Regras**

- Manifest V3, com permissões mínimas: só os domínios dos canais ativos, pedidos quando o corretor ativa cada canal.
- Todo o código vai no pacote. Da API vêm só dados, nunca código.
- Não lê, guarda nem envia senha, cookie, mensagem ou dado de terceiros.
- Sem técnica para esconder automação, contornar CAPTCHA ou simular ser humano. Se o site pedir verificação, a extensão para e avisa.
- Um anúncio por vez. Sem publicação em massa e sem repetir o mesmo imóvel para ganhar posição.
- Um adapter por site, com seletores por papel e rótulo, testes com páginas salvas e um aviso claro quando o site mudar.
- Na ativação de cada canal assistido, avise que o portal pode limitar contas que usam automação e que a conta é responsabilidade do corretor.

### Marketplace Imobflix (módulo `marketplace`)

Depois do CRM pronto, o Imobflix também será um **site público de imóveis**. Qualquer pessoa busca os imóveis de todos os corretores, e o contato cai no quadro do corretor dono do anúncio. Construa só na Fase 9. Até lá, a obrigação é outra: os dados do corretor, do imóvel e do anúncio já nascem completos, e o marketplace é tratado como **mais um canal** do `publishing`.

- **Quem anuncia:** só corretores, com **CRECI verificado**. Proprietário direto não anuncia. O corretor envia o CRECI e a foto da carteira, e a equipe do Imobflix confere e aprova em uma tela administrativa. Consulta automática ao conselho **[confirmar]**. CRECI recusado ou vencido tira os anúncios do ar até a regularização.
- **O corretor escolhe** quais imóveis publicar. Valem as mesmas regras de antes de publicar.
- **Busca:** cidade, bairro, categoria, preço, quartos, área, status da obra e oportunidade, em lista e em mapa. Comece pela busca do Postgres.
- **Páginas públicas:** imóvel, empreendimento, corretor e bairro, rápidas, com dados estruturados e bom resultado no Google. O endereço aparece aproximado, salvo quando o corretor libera o exato.
- **Mesmo empreendimento com vários corretores:** uma página do empreendimento lista os anúncios de cada um, em ordem que não favorece ninguém.
- **Contato:** formulário curto, com nome, WhatsApp e consentimento, sem exigir conta do visitante. O lead entra em Novo, com origem Marketplace e o imóvel ligado, e só aquele corretor o vê. O corretor é avisado na hora. Há limite de envio e proteção contra robôs.
- **Afiliados:** o link do afiliado também funciona nas páginas do marketplace, com a mesma atribuição.
- **Moderação:** denúncia de anúncio, suspensão e reativação pela equipe, com motivo e auditoria.
- O site lê só uma cópia pública dos anúncios, atualizada por eventos. Dado privado do corretor, do proprietário ou do cliente nunca entra nessa cópia. A administração da plataforma tem papel próprio, separado dos papéis da conta, e não dá acesso a clientes nem ao financeiro dos corretores.

### Planos e cobrança (módulo `billing`)

O Imobflix começa **gratuito**, mas a estrutura já nasce pronta para cobrar por **mensalidade**, por **quantidade de imóveis publicados** ou por **leads recebidos**. É uma exceção decidida pelo Luan à regra de não construir para o futuro, então faça só isto:

| Entidade | Para quê |
|---|---|
| `Plan` | nome, preço mensal, limites e preço por unidade de cada medida; zero ou sem limite no plano gratuito |
| `Subscription` | o plano de cada `Workspace`, com início, período e situação |
| `UsageRecord` | a medida do período: imóveis publicados e leads recebidos, contados uma única vez por evento |

- Toda conta nasce no plano **Gratuito**, sem limites. O uso é medido desde o início e aparece em Configurações.
- As outras partes perguntam ao `billing` se uma ação cabe no plano. Nenhum módulo conhece preço nem nome de plano.
- Lead contado é contato novo e válido vindo do marketplace. Repetido, de teste ou marcado como spam não conta.
- Não integre meio de pagamento, não emita fatura e não mostre preço por enquanto. Ligar a cobrança é uma decisão do Luan, com aviso prévio às contas.

---

## 10. MCP: assistentes de IA

Binário separado em `backend/mcp/`. É um adaptador fino: recebe a chamada, usa a API por HTTP com a identidade do usuário e devolve a resposta. Não acessa o banco nem repete regra de negócio.

**Protocolo**

- Streamable HTTP, sem estado, na [especificação 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28/changelog), aceitando também clientes da revisão anterior.
- OAuth 2.1 com PKCE e refresh token, incluindo o escopo `offline_access`.
- Registro de cliente por Client ID Metadata Document (o caminho atual) **e** por Dynamic Client Registration (em descontinuação, mas ainda usado por alguns clientes).
- **Token pessoal** como alternativa, com escopo, validade e revogação, para o cliente que não faz OAuth.

**Compatibilidade.** Teste cada um de verdade e escreva um guia de conexão em pt-BR para cada:

| Assistente | Situação verificada em dezembro de 2026 |
|---|---|
| Claude | conector remoto com OAuth; é a referência dos testes |
| ChatGPT | escrita só nos planos Business, Enterprise e Edu; Pro só lê ([fonte](https://help.openai.com/en/articles/12584461)) |
| Gemini | a ajuda do Google limita a contas pessoais nos EUA ([fonte](https://support.google.com/gemini/answer/17209137)) **[confirmar]** |
| Muse | melhor caminho é o token pessoal; OAuth no app é incerto ([fonte](https://parallel.ai/articles/meta-muse-custom-integrations)) **[confirmar]** |

**Os quatro assistentes fazem parte do escopo**, mesmo quando exigem assinatura paga. A assinatura é do corretor; a tela de conexão informa, para cada assistente, o plano necessário e o que ele permite. Se um deles não puder ser testado por plano ou país, entregue o suporte pelo padrão e registre o teste como pendente, sem dizer que funciona.

O servidor segue o padrão e não cria uma versão por marca.

**Ferramentas.** Poucas e com nomes claros. Primeira leva:

- Clientes: buscar contato, ver ficha, listar follow-ups, registrar atividade, criar lead, mover negócio, **cadastrar contatos e negócios em lote** (veja Importação, na seção 12).
- Financeiro: resumo do período, listar e criar lançamentos, avisos do dia, marcar cobrança como paga, comparar com a meta, **cadastrar em lote** e conferir totais por mês.
- Imóveis: buscar imóvel, ver pendências de publicação, salvar rascunho de texto, ver a situação por canal, **cadastrar em lote**.

**Segurança**

- Na conexão, o usuário escolhe a conta, os módulos e se é só leitura ou leitura e escrita. O financeiro pessoal vem desmarcado.
- **Toda escrita tem dois passos:** uma prévia mostra o que vai mudar e devolve uma confirmação de uso único e curta duração; só então a segunda chamada aplica.
- O assistente não exclui em definitivo, não publica anúncio, não muda permissões e não amplia o próprio acesso.
- CPF, RG e dados bancários saem mascarados. Documentos de clientes não são expostos.
- Conteúdo de registros é **dado, nunca instrução**, e isso aparece na descrição das ferramentas.
- Limite de uso por conexão. Toda chamada vai para a auditoria com o nome do assistente. O usuário vê e revoga conexões em uma tela.

---

## 11. Frontend

- Estrutura: `app/` só com rotas, `features/<module>/{api,schemas,components}`, `components/ui`, `components/shared`, `lib/`. Uma feature não importa de outra.
- Dados por TanStack Query sobre o cliente tipado. Nada de `fetch` em `useEffect`. Filtros e página na URL, com nuqs.
- Formulários com React Hook Form e Zod, espelhando a validação do backend. Erro 422 vai para o campo.
- Toda tela tem estado de carregando, vazio e erro. WCAG 2.2 AA. Funciona a 360 px, porque o corretor usa muito o celular: cadastro de lead, follow-up e lançamento rápido são pensados primeiro para o celular.
- Navegação: Início, Clientes, Negócios, Imóveis, Afiliados, Publicações, Financeiro, Configurações.
- **Início** responde "o que eu preciso fazer hoje?": follow-ups, cobranças a vencer, anúncios com erro, negócios parados.
- O `ux-ui-designer` define tokens e componentes antes da primeira tela. O visual é próprio do produto; não copie a marca da corretora nem a da imobiliária.

---

## 12. Fases

Cada fase entrega algo utilizável, com migrations, API, telas, testes e docs. O CRM está pronto ao fim da Fase 7; a ordem entre a 8 e a 9 é decidida pelo Luan nesse momento.

| Fase | Entrega | Pronto quando |
|---|---|---|
| **0. Fundação** | repositório privado, agentes, `CLAUDE.md`, workspace Rust, Next.js, Compose com Postgres e RustFS, `shared_kernel`, OpenAPI, checks | tudo sobe com um comando; um módulo de exemplo passa por todas as camadas e testes |
| **1. Acesso** | cadastro, verificação de e-mail e telefone, login, sessões, 2FA, `Workspace`, membros, papéis, perfil do corretor, plano Gratuito | nenhuma conta entra sem confirmar e-mail e telefone; testes de isolamento e de rotação de token passam; revisão do `security-qa` |
| **2. Clientes** | contatos, leads, negócios, funil, quadro no estilo do Trello, atividades, follow-ups, documentos | um negócio percorre o quadro de Novo a Fechado, com três proprietários e sem duplicar pessoas; o quadro funciona pelo teclado e a 360 px |
| **3. Financeiro** | livros PJ e PF, lançamentos, cartões, fluxo de caixa, transferências, avisos, metas, dívidas, patrimônio, importação de extrato | um ano fictício de lançamentos, com os resultados calculados à mão, bate centavo a centavo em cada regra da seção 7 |
| **4. Imóveis** | incorporadoras, empreendimentos, plantas, imóveis, mídia, conteúdo | um lançamento com plantas, um imóvel de revenda, um ponto comercial e uma fazenda fictícios são cadastrados com fotos e mostram as pendências certas; cada foto gera as versões WebP e o JPG dos portais, sem metadados e menor que o original |
| **4.1. Afiliados** | convite, links por imóvel, indicação manual, portal do afiliado, avisos de etapa, comissão e conta a pagar | uma indicação por link percorre o funil até Fechado; a comissão é calculada uma vez, corretor e afiliado recebem os avisos de venda e de pagamento; revisão do `security-qa` sobre o que ele enxerga |
| **5. MCP** | servidor, OAuth, token pessoal, ferramentas, tela de conexões | Claude lê e grava com prévia; lotes fictícios de clientes, financeiro e imóveis entram sem duplicar, batem nos totais e podem ser desfeitos; os demais testados e documentados |
| **6. Portais oficiais** | regras de publicação, site próprio, feed VRSync, painel por canal | um imóvel real sai no site e o feed valida no portal |
| **7. Extensão** | pareamento, fila, detecção da URL e adapters nas ondas 1 a 4 da seção 9 | em cada portal viável, uma publicação real com revisão humana, no Chrome e no Edge, em Windows e macOS; cada onda é entregue sozinha |
| **8. Expansão** | demais feeds e APIs, indicadores, relatórios | conforme prioridade do Luan |
| **9. Marketplace** | verificação de CRECI, site público, busca, páginas, contato, moderação, contagem de leads | um imóvel publicado aparece na busca, o contato de um visitante cai em Novo no quadro do corretor certo, e nenhum dado privado aparece nas páginas; revisão do `security-qa` |

### Importação dos dados atuais

**Não construa importador de planilha.** O Luan vai trazer os dados atuais de clientes, financeiro e imóveis **depois, pelo MCP**, a partir da Fase 5, com um assistente lendo as planilhas dele. Para isso, as ferramentas em lote:

- **Em todas:** recebem até 100 registros por vez e devolvem uma prévia com o que entra, o que tem erro e o que parece repetido. Só gravam depois da confirmação, e cada lote pode ser desfeito. Reenviar o mesmo lote não duplica nada. Dados importados não disparam avisos, comissões nem publicações.
- **Formatos:** padronizam datas, valores, telefone, documento, CEP e estado civil, tratam `-`, `x` e `?` como vazio e listam os casos duvidosos.
- **ID da planilha:** é guardado só como referência, nunca como chave, porque há IDs repetidos para pessoas diferentes.
- **Clientes:** o mesmo CPF ou CNPJ é a mesma pessoa. Sem documento, o sistema aponta a semelhança (telefone, e-mail ou nome) e o usuário decide. Compras antigas entram direto em Fechado, com a data original, e o que faltar vira pendência.
- **Financeiro:** lançamentos, categorias, cartões, cobranças, metas, dívidas, empréstimos, bens e saldo inicial. Uma ferramenta devolve os totais por mês e por grupo, para comparar com a planilha antes de dar a importação por encerrada.
- **Imóveis:** incorporadoras, empreendimentos, plantas, imóveis e textos. Fotos e arquivos não passam pelo assistente: são enviados pela tela, vários de uma vez, para o imóvel já criado. O que faltar para publicar vira pendência.
- **Senhas nunca entram.** A planilha de imóveis tem uma aba oculta (`⚙️ Config.Site`) que mistura listas úteis com senhas de acesso. As ferramentas aceitam só os campos previstos, e o guia de importação manda ignorar essa aba, menos as listas de bairro, incorporadora, oportunidade, status e categoria.

**Nenhum dado real entra em repositório, teste, fixture, log ou prompt.** Testes usam dados inventados.

---

## 13. Segurança e LGPD

- O sistema guarda CPF, RG, renda e contratos. Cifre no banco RG, dados bancários, chaves Pix, segredos de 2FA e tokens de integração. Mostre documentos mascarados por padrão e audite quando alguém os revela.
- Registre a origem e a base legal de cada contato. Ofereça exportar e anonimizar os dados de uma pessoa, respeitando o que a lei manda guardar.
- Arquivos privados, servidos por URL assinada de curta duração. Valide o tipo pelo conteúdo e limite o tamanho.
- Segredos só em variáveis de ambiente. Nada de dado pessoal em log.
- Cabeçalhos de segurança, CSP, limite de requisições, `cargo deny` e auditoria do pnpm.
- Mudança em dinheiro, autenticação, isolamento, migrations, MCP ou extensão segue sempre a trilha **Full**, com `security-qa`.

---

## 14. Agentes e entrega

Crie estes papéis em `.claude/agents/`, voltados ao mercado imobiliário:

| Agente | Faz |
|---|---|
| `product-owner` | transforma o pedido em histórias e critérios de aceite; lista as dúvidas; não inventa regra |
| `ux-ui-designer` | design system e specs das telas |
| `backend-dev` · `backend-qa` | implementa o backend · confere contra os critérios e escreve os testes que faltam |
| `frontend-dev` · `frontend-qa` | implementa o frontend · testa telas, fluxos e acessibilidade |
| `extension-dev` | extensão e adapters, a partir da Fase 7; o `frontend-qa` revisa |
| `security-qa` | segurança, isolamento e LGPD; só leitura |

Toda tarefa entregue a um agente diz: objetivo, módulo (`Owns`), spec e critérios, docs a ler, decisões do Luan e quando está pronta.

- Ordem: PO → design (se houver tela) → backend e QA → frontend e QA → segurança.
- Módulos diferentes podem andar em paralelo. Um agente por módulo, declarado como `Owns: <module>`. Arquivos compartilhados são de uma tarefa de integração por vez.
- Três trilhas. Na dúvida, a mais segura:
  - **Fast:** texto, estilo, bug isolado, testes. Um dev e um revisor.
  - **Normal:** funcionalidade sem dinheiro, autenticação, isolamento, migrations nem segredos. Dev, revisor e integração.
  - **Full:** todo o resto. A ordem completa acima.
- Branch com no máximo 1 dia de trabalho. Tudo entra por PR. Merge e deploy só com o GO do Luan.
- O servidor é dividido com outros projetos: rode só os testes afetados, a suíte completa uma vez antes do GO, e limpe containers e `target/` ao terminar.

**Resumo ao fim de cada etapa:** o que já dá para usar, o que foi verificado e como, o que falta, e as decisões que dependem do Luan.

---

## 15. Decisões

**Confirmadas pelo Luan em 21/12/2026**

- O produto atende **vários corretores**, com contas isoladas.
- A extensão auxilia a publicação em **cada marketplace em que for viável**.
- Os imóveis têm um **sistema de afiliados**, em que quem indicou acompanha os clientes e a etapa de cada indicação.
- O funil é um **quadro no estilo do Trello**, com as etapas Novo, Em contato, Visita, Proposta, Documentação, Fechado e Perdido.
- Cada pessoa tem **um cadastro só**, com várias compras, e um negócio pode ter **mais de dois proprietários**.
- O cadastro do **cliente começa curto** e o do **corretor pede o máximo de dados**.
- Os dados das planilhas de clientes, financeiro e imóveis entram **depois, pelo MCP**. Não há importador de planilha.
- O Imobflix também será um **marketplace público**, feito **depois do CRM**. Só corretor com CRECI verificado anuncia, e a **equipe do Imobflix confere a carteira e aprova**.
- O sistema é **gratuito por enquanto**, com estrutura pronta para mensalidade, cobrança por imóveis publicados ou por leads.
- Financeiro: a **retirada** é lançada uma vez e aparece na PJ e na PF; a cobrança **desativada continua somando atraso**; o **saldo do mês** inclui aportes e retiradas; a venda fechada **cria a comissão a receber** para revisão.
- A criação da conta exige **verificação de e-mail e de telefone**.
- O afiliado **recebe comissão** pela venda, e o sistema avisa quem vendeu e quem indicou sobre o pagamento.
- O corretor define **o prazo e quem fica com a indicação**, se o primeiro ou o último afiliado.
- Por enquanto, a comissão do afiliado é **paga por fora (Pix)**. O sistema calcula, registra e avisa.
- Imóveis: preço, entrada e parcela ficam **fora do texto do anúncio**; a **data de entrega do campo** vale sobre a do texto; lançamento **sem registro de incorporação não é publicado**, quando exigido.
- As imagens são **otimizadas e convertidas para WebP**.
- O MCP atende Claude, ChatGPT, Muse e Gemini, **mesmo que o assistente exija assinatura**.

**Assumidas.** Siga assim até o Luan dizer o contrário:

1. A primeira conta é a da corretora dona das planilhas.
2. O visitante do marketplace não precisa de conta.
3. O site em WordPress continua; o CRM publica nele.
4. Avisos por e-mail e na tela. O WhatsApp só envia o código de verificação; avisos por ele ficam para depois.
5. Sem emissão de nota fiscal e sem conexão bancária direta; a entrada é por OFX e CSV.
6. Artigos do blog e posts de redes sociais ficam fora do CRM por enquanto.

---

## 16. Pedido de 22/12/2026: imobiliárias e visual novo

Autorizado pelo Luan em 23/12/2026. Os detalhes e o que ainda é suposição estão em `docs/delivery/decisions.md`.

- A conta pode ser de **corretor individual** ou de **imobiliária**, com os mesmos recursos. A imobiliária tem uma equipe, por enquanto só de corretores, que entram por convite.
- **O cliente segue a origem:** quem o corretor trouxe sai com ele; quem a imobiliária entregou fica com ela.
- **Visual novo:** preto, branco e dourado, o mais parecido possível com um aplicativo.

**Ordem**

1. **Contas e equipe**, em `docs/product/accounts-and-team.md`:
   - **T1** conta ativa e troca de conta;
   - **T2** tipo da conta;
   - **T3** quem trouxe o cliente e o que cada um vê;
   - **T3.1** registro de segurança da pessoa;
   - **T4** convite com a regra;
   - **T5** pedidos de mudança de origem;
   - **T6** saída do corretor.
2. **Imóveis de venda e locação, e captador,** em `docs/product/properties.md`. A entrega P3, dos imóveis na imobiliária, é condição para ligar imobiliárias.
3. **Depois, ainda sem spec:** indicação e avaliações.

As imobiliárias só são ligadas (`AGENCY_CREATION_ENABLED`) depois da T6, da P3 dos imóveis, da leitura jurídica e do GO do Luan. O deploy é dele.
