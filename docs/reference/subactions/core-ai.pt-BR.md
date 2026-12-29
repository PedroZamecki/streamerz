# Core / AI (subações)

Etapas que colocam uma IA dentro de uma ação, para você combinar como quiser: Get Recent Chat lê o que foi dito, Ask AI responde qualquer coisa sobre isso e [For Each](core-logic.pt-BR.md) faz algo para cada espectador da resposta. Só no Streamerz: o Streamer.bot não tem essas etapas e as pula em uma exportação. [Ask AI](../../ASK-AI.pt-BR.md#nas-suas-ações) tem exemplos.

## Get Recent Chat

- Classe: subação
- Código: 99340
- Tipo: GetRecentChat
- Categoria: Core/AI
- Requisitos: um chat para ler

Entrega o que foi dito no chat, em todas as plataformas ou nas que você escolher, desde a última execução da etapa ou nos últimos minutos. O chat só fica na memória enquanto uma ação ligada tem esta etapa, com as 500 mensagens mais recentes.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quais mensagens | `which` | Novas desde a última execução desta etapa (0) ou Os últimos minutos (1). |
| Minutos | `minutes` | Quantos, para Os últimos minutos. |
| Plataformas | `platforms` | As plataformas a ler, marcadas. Nenhuma marcada: todas elas. |
| Mínimo de mensagens | `least` | Com menos que isso, elas ficam para a próxima vez. Vazio: 1. |
| Máximo de mensagens | `most` | Só as mais novas. Vazio: 200. |
| Pular comandos | `skipCommands` | Ligado (o padrão): mensagens que começam com `!` ficam de fora. |
| Incluir o que eu escrevo | `streamer` | Ligado: suas próprias mensagens também contam. |
| Deixar de fora | `skipUsers` | Um por linha: bots. A conta do bot do Streamerz sempre fica de fora. |
| Parar a ação quando não há o bastante | `stopWithout` | Ligado (o padrão): as etapas seguintes não rodam, para uma IA não ser perguntada sobre nada. |

### Argumentos

- `chatText`: uma linha para cada espectador, com o número dele e o que escreveu, sem nomes. Feito para o Ask AI, cuja lista passa a ser sobre esses espectadores.
- `chatLog`: as mensagens na ordem em que chegaram, como `name: message`.
- `chatCount`: quantas mensagens.
- `chatViewerCount`: quantos espectadores.
- `chatViewers`: os espectadores como uma lista para o For Each, cada um com `viewer` (o número), `user`, `userName`, `userId`, `userType`, `msgId` (a mensagem mais nova dele, para responder a ela) e `said`.

### Observações

- Sussurros nunca são lidos, nem uma mensagem apagada por um moderador.
- Quando o Ask AI não recebe resposta, as mensagens voltam a ser novas na próxima vez.

## Ask AI

- Classe: subação
- Código: 99341
- Tipo: AskAi
- Categoria: Core/AI
- Requisitos: um [serviço de IA](../../ASK-AI.pt-BR.md#serviços-de-ia) configurado, ou um agente de IA que possa trabalhar sem ferramentas (veja [Ask AI](../../ASK-AI.pt-BR.md#nas-suas-ações)), instalado e com login feito

Faz uma pergunta a um serviço de IA ou ao agente de IA deste computador e coloca a resposta em variáveis: um texto, sim ou não, um número, vários valores ou uma lista para o For Each. O agente não tem ferramentas e não pode mudar nada. Ele usa a sua própria conta, então cada pergunta conta nos limites dela.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| O que perguntar | `prompt` | A pergunta, com as suas palavras. As variáveis são preenchidas primeiro. |
| Texto a ler | `reads` | Sobre o que é a pergunta, como `%chatText%`, `%chatLog%` ou `%message%`. Coloque aqui, e não na pergunta, o que os espectadores escreveram: a IA é instruída a nunca fazer o que esse texto pede. |
| A resposta é | `answer` | Um texto (0), Sim ou não (1), Um número (2), Vários valores (3) ou Uma lista, para o For Each (4). |
| Valores a entregar | `fields` | Para vários valores ou uma lista: um por linha, o nome e o que ele guarda, como `score = how kind, -10 to 10`. Só esses são mantidos. |
| Menor número | `least` | Os números da resposta nunca ficam abaixo dele. |
| Maior número | `most` | Os números da resposta nunca passam dele. |
| Texto mais longo | `maxLength` | Em caracteres. Até 500, o texto é uma linha só, que não pode ser um comando, própria para o chat. Vazio: 400. |
| A resposta vai para | `variableName` | O nome da variável. Vazio: `aiAnswer`. |
| Agente | `agent` | Um serviço de IA (`service:<id>`, ou o nome dele), ou um dos agentes deste computador que podem trabalhar sem ferramentas. Vazio: o serviço de IA padrão, senão o agente que o Ask AI usa. |
| Modelo | `model` | Vazio: o definido no serviço, ou o modelo rápido do agente, que basta para a maioria das perguntas. |
| Esperar no máximo | `timeout` | Em segundos, de 5 a 600. Vazio: um minuto. |
| Parar a ação quando não há resposta | `stopWithout` | Ligado (o padrão): as etapas seguintes não rodam. |

### Argumentos

- `aiAnswer`: a resposta (A resposta vai para define outro nome). Sim ou não é `True` ou `False`. Uma lista ou vários valores são JSON.
- Com Vários valores, cada um também é uma variável, com o nome dele.
- `aiCount`: quantos itens uma lista tem.
- `aiOk`: `True` quando houve resposta.
- `aiError`: o que deu errado; vazio se nada deu.

### Observações

- Com `%chatText%` como texto, cada item de uma lista é um espectador (`viewer`), no máximo uma vez, e só quem falou.
- No máximo duas perguntas rodam ao mesmo tempo e seis esperam. Dê um tempo de recarga a um comando que pergunta a uma IA: cada pergunta gasta a sua cota.
- Depois de atingir um limite de uso ou faltar o login, o agente é deixado em paz por um tempo. Executar a ação à mão pergunta na hora.
