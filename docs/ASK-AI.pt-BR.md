# Perguntar à IA

Um chat ao lado de qualquer página com um agente de IA que já está instalado no seu computador. Ele explica o que está
na tela e cria ou muda coisas: um visual inteiro, alertas, comandos, cenas no OBS. Fica desligado até você
ligá-lo em **IA e MCP**, e enquanto está desligado nada dele roda.

Este chat não precisa de chave: ele inicia o agente que você usa (Claude Code, Codex, OpenCode, Gemini CLI ou qualquer um
que fale o Agent Client Protocol) com o login que esse agente já tem. As suas ações também podem perguntar a um
[serviço de IA](#serviços-de-ia) com uma chave sua, ou a um modelo que roda neste computador.

## Agente e modelo

Clique no modelo abaixo da caixa de mensagem. A lista abre acima: seus agentes à esquerda, os modelos do escolhido
no meio e, à direita, o quanto o modelo em uso pensa. Cada modelo mostra a versão exata (Opus 5.6, não só
Opus), também quando é o padrão do agente. Versões antigas ficam em **Mostrar mais**. A estrela mantém um modelo
nos favoritos, a busca procura em todos os agentes, e Ctrl+1 a Ctrl+9 escolhem na lista.

A escolha vale para as conversas novas. Trocar de agente no meio de uma conversa mantém a conversa: o novo lê
o que foi dito. Os modelos listados são os do próprio agente. Agentes que não guardam uma lista no disco são
consultados na primeira vez que você os abre, o que leva alguns segundos.

## Como pedir

- **Cite suas próprias coisas** com `@`: digite e escolha uma ação, comando, temporizador, fila, overlay, ou uma cena ou fonte do OBS. O agente recebe exatamente
  aquela, não um palpite pelo nome.
- **Anexe** imagens, textos, sons e vídeos pelo clipe, arrastando para a conversa ou colando uma
  captura de tela. Até 10 arquivos de 20 MB por mensagem. O agente vê as imagens e lê os textos. De um som
  ou vídeo ele recebe só o caminho, para usar em um overlay ou uma ação.
- **Continue digitando enquanto ele trabalha**. Enter coloca a mensagem na fila, e ela é enviada quando o trabalho termina. Ctrl+Enter
  a manda direto para o trabalho em andamento, para quando o agente está indo para o lado errado. A fila pode ser editada ou esvaziada.
- **Volte atrás** com **Editar e reenviar** em uma das suas mensagens: o que veio depois dela é esquecido, e o que
  mudou na sua configuração continua. A seta para cima em uma caixa vazia traz de volta o que você enviou antes.
- Selecione palavras de uma resposta e escolha **Perguntar sobre isto** para citá-las.
- O que você digitou e não enviou fica na conversa, também depois que o Streamerz fecha.

Quando a decisão é sua (uma cor, quais plataformas), o agente pergunta com botões para escolher e um espaço para
as suas palavras, e espera.

## Permissões

Cada conversa tem uma de quatro, e Configurações tem a que as conversas novas começam usando:

| Permissão | Mudanças dele no Streamerz | Apagar, OBS, sua live |
| --- | --- | --- |
| Planejar antes | Não muda nada: diz o que faria | O mesmo |
| Confirmar mudanças | Pergunta | Pergunta |
| Aplicar diretamente | Executa, e cada mudança pode ser desfeita | Pergunta |
| Acesso total | Executa | Executa |

Um plano termina com **Pode fazer** e **Mudar o plano**. Executá-lo volta para a permissão que a conversa tinha antes.

**Sempre permitir nesta conversa**, em uma pergunta, permite aquela mesma operação pelo resto da conversa. Ler
nunca pede permissão. Em vez de só recusar, você pode escrever o que fazer no lugar. Senhas, pedidos brutos ao OBS e coisas assim ficam fora do alcance em qualquer permissão.

Só a janela do Streamerz pode permitir algo ou dar acesso total. Um programa conectado por MCP não pode
responder por você.

## Enquanto ele trabalha

A última linha da conversa diz o que o agente faz agora (pensando, escrevendo, preparando uma chamada, usando uma
ferramenta pelo nome), quantas etapas já fez e há quanto tempo. Quando não vem nada dele por 20 segundos, a linha
avisa, e depois de 90 diz que ele pode estar travado. Uma ferramenta trabalhando ou uma pergunta para você não contam como silêncio.

Uma chamada que falhou e que o agente superou fica recolhida com as terminadas, que dizem quantas falharam.
Clique em uma etapa para ver com o que foi chamada e o que respondeu.

Ferramentas que não funcionam neste computador (as de desenvolvimento, uma câmera que não existe) não são oferecidas ao
agente, então ele não tenta usá-las.

## O que ele mudou

Quando termina, um cartão diz quanto tempo levou e lista cada coisa criada, mudada ou apagada. Clique em uma para abri-la
na página dela. **Desfazer** reverte uma, **Desfazer tudo** reverte o pedido inteiro. Se você mudou a mesma coisa depois, ele
avisa em vez de perder a sua mudança. O que aconteceu fora da sua configuração (uma mensagem enviada, uma cena no OBS) não está
na lista e não pode ser desfeito por aqui.

## Suas conversas

Na página inteira (**Abrir espaço completo**), suas conversas ficam em uma coluna à esquerda. No painel pequeno, ficam no
relógio. A busca olha tudo o que foi dito. Você pode começar uma segunda conversa ou ler uma antiga enquanto uma
trabalha, e uma linha diz onde o trabalho está. Um pedido roda de cada vez. **Copiar a conversa inteira** a copia como texto.

Se o Streamerz estiver atrás de outra janela quando o trabalho terminar ou precisar de você, o sistema mostra uma notificação.

## Quando algo dá errado

O assistente continua sozinho, de onde estava:

- **A conexão caiu, ou o provedor está ocupado**: depois de 3 segundos, depois com esperas cada vez maiores.
- **Você atingiu um limite de uso**: quando o limite acabar. A conversa diz quando. Escolha outro modelo ou agente para
  continuar na hora.
- **O agente ficou em silêncio ou travou**: ele é iniciado de novo. É avisado de quais chamadas terminaram, para
  não fazê-las duas vezes.
- **O Streamerz fechou ou travou**: suas conversas ficam neste computador (`ai-chats.json`, legível só por você). Uma
  interrompida há pouco continua, uma mais antiga tem um botão **Continuar**.

A conversa mostra o que está esperando, e **Parar** encerra a espera. Ela só chama você quando é preciso: para entrar, para
adicionar crédito, ou quando um limite só acaba em mais de um dia. Todos os casos estão em [RECOVERY.md](RECOVERY.md).

## Estado e sons

O botão fica na ponta direita da barra de baixo. Arraste-o para fora para deixá-lo flutuando sobre a página, e solte-o na barra
para devolvê-lo. Ele mostra pela cor o que o assistente está fazendo: trabalhando, esperando sua resposta, terminado ou
parado por um problema. Um som curto toca quando ele termina e outro quando precisa de você ou falha. Eles
tocam na saída do monitor (**Sons**, Saída), então, com um dispositivo separado, seu público não ouve.
Desligue-os em **IA e MCP**.

## Receitas

Uma receita é uma tarefa com as etapas escritas: de qual exemplo partir, quais ferramentas usar e o que
conferir. Escolha uma, acrescente o que quiser com as suas palavras e envie. O agente recebe as etapas, e a conversa
mostra só o seu pedido.

Há receitas para overlays (um visual inteiro, alertas, uma caixa de chat, telas de espera, uma meta, redes sociais,
presentes do TikTok), a live (uma conferência antes de entrar ao vivo, cenas verticais, transições), o chat (um comando, agradecimentos, lembretes, pedidos
de música, uma ação com IA) e correção de problemas. Escreva a sua em **Nova receita**. Qualquer outro assistente lê as mesmas
pela ferramenta MCP `recipes`.

## Nas suas ações

Uma IA pode trabalhar dentro das suas ações, sem conversa aberta e sem janela: um dos mesmos agentes, ou um
[serviço de IA](#serviços-de-ia). Três etapas e um gatilho fazem isso, e funcionam junto com todas as outras etapas do Streamerz:

| Etapa | O que dá |
| --- | --- |
| **Get Recent Chat** | O que foi dito desde a última execução, ou nos últimos minutos |
| **Ask AI** | Uma resposta em variáveis: um texto, sim ou não, um número, vários valores ou uma lista |
| **For Each** | Roda suas etapas para cada item de uma lista, como o espectador de que o item fala |
| **Chat Gathered** (gatilho) | Mensagens que merecem resposta, algumas por vez: com as suas palavras, perguntas, ou ditas a você |

Algumas coisas que elas fazem:

- **A cada 5 minutos, espectadores gentis ganham pontos e os grosseiros perdem.** Temporizador, Get Recent Chat, Ask AI (uma lista,
  `change = -10 to 10`), For Each com Global (Set) no usuário. O modelo **Bonzinho ou malvado (IA)** é este, pronto para mudar.
- **O chat recebe respostas.** Chat Gathered, Ask AI (uma lista, `answer = a resposta`), For Each com Reply. Veja
  [Uma IA que responde o chat](#uma-ia-que-responde-o-chat).
- **O que eu perdi?** `!recap`, Get Recent Chat (os últimos 10 minutos), Ask AI (um texto, lendo `%chatLog%`), Reply.
- **A sala acompanha o chat.** Temporizador, Get Recent Chat, Ask AI (uma palavra para o clima), Switch, e uma cena, uma luz ou um som para cada.
- **Isso é uma pergunta para mim?** Em um chat pequeno, a cada mensagem: Ask AI (sim ou não, lendo `%message%`), If/Else, e uma fixação ou um som.
- **A melhor piada da hora.** Temporizador, Get Recent Chat, Ask AI (uma lista de um item), For Each e um shoutout.
- **Dê um nome à live.** Ask AI (vários valores: um título e uma pergunta de enquete), Update Stream, Create Poll.

Você também pode simplesmente pedir: o assistente conhece essas etapas.

O que saber:

- Funciona com qualquer serviço de IA, e com Claude Code e Codex, que podem ser mantidos longe de todas as ferramentas. O que os espectadores escrevem pode pedir qualquer coisa, então
  o agente lê sem nada nas mãos, e só voltam os valores que você pediu, dentro da sua faixa.
- `%chatText%` tem números no lugar dos nomes. `%chatLog%` tem os nomes.
- Cada pergunta conta nos seus próprios limites com aquele agente, ou é cobrada na sua conta daquele serviço. O modelo rápido
  é usado, a menos que você escolha outro, e nada é perguntado enquanto ninguém escreve.
- Quando não há resposta, a ação para, avisa uma vez, e o chat espera a próxima vez.

## Serviços de IA

**IA e MCP**, **Serviços de IA**, **Adicionar serviço de IA**. Escolha um, cole uma chave da sua conta lá e salve: o Streamerz lê
quais modelos ele tem e escolhe o menor mais novo, que é rápido, barato e basta para o chat. **Testar** pede uma palavra a ele.

| Serviço | Precisa de |
| --- | --- |
| Anthropic, OpenAI, Google Gemini, OpenRouter, Groq, Mistral, DeepSeek, xAI | Uma chave. As perguntas são cobradas na sua conta lá |
| Ollama, LM Studio | Um modelo baixado nele. Roda no seu computador: sem chave, sem custo por pergunta, mas usa a sua placa de vídeo enquanto você joga |
| Outro | O endereço de qualquer serviço que fala o chat completions da OpenAI |

- A chave fica criptografada com os seus outros logins, só vai para aquele serviço, e só por https (http simples é aceito neste
  computador e na rede dele). Nenhum assistente pode lê-la nem definir uma, e mudar o endereço a descarta.
- Cada serviço tem **limites**: 60 perguntas por hora e 300.000 tokens por dia, até você mudar. Depois disso ele fica
  quieto até a próxima hora ou o próximo dia.
- A tabela mostra o que foi perguntado a cada um hoje e neste mês, e quanto custou quando você preenche os preços.
- O marcado como **padrão** é perguntado quando uma etapa não diz qual. Sem um padrão, é o agente instalado aqui.

## Uma IA que responde o chat

Adicione o modelo **IA responde o chat**. Ela ouve o que dizem a você ou ao bot e o que começa com `!ask`, junta tudo por 10
segundos e responde com uma pergunta só. As configurações:

- **O que ela responde**: menções, as suas palavras, toda pergunta, ou tudo. Bots e comandos ficam de fora.
- **O que ela diz**: o que ela sabe (horários, regras, links) e como ela fala. Desligue **Responder no chat** para experimentar:
  o que ela diria vai só para a página Log.
- **Com que frequência**: por quanto tempo ela junta, quantas mensagens não esperam por isso, o máximo de respostas por vez, o
  descanso entre duas vezes, e quanto tempo até o mesmo espectador contar de novo.
- **Qual IA**: um serviço, um agente e um modelo, pelo nome.

Uma mensagem apagada por um moderador nunca é respondida, nem o que o próprio Streamerz disse.

### Quanto custa

Você paga pelo que é lido e pelo que é escrito, em tokens (umas quatro letras cada). Uma mensagem com as instruções dá uns 900
lidos e 60 escritos, então, mensagem por mensagem, uma live de 3 horas custa cerca de:

| Chat | Um modelo pequeno (US$ 0,10 e 0,50 o milhão) | Um grande (US$ 4 e 20 o milhão) |
| --- | --- | --- |
| 20 mensagens por minuto | US$ 0,40 | US$ 17 |
| 300 mensagens por minuto | US$ 6,50 | US$ 260 |

Ler tudo só é barato com um modelo pequeno e um chat pequeno. Ouvir só o que é com ela, e perguntar uma vez por várias
mensagens, tira a maior parte disso: as instruções são pagas uma vez a cada rodada, e não por mensagem. Os preços
mudam, então veja a página do próprio serviço.

## O que ele vê

Com **Anexar a página em que estou**, a mensagem leva o que a página mostra, sem senhas, links, caminhos de arquivos
ou texto do chat. Uma página longa é reduzida a 32 KB; o agente lê o resto com as ferramentas quando precisa.
**Inspecionar** mostra exatamente o que será enviado. A mesma página não é enviada duas vezes na mesma conversa.

O agente trabalha em uma pasta vazia só dele, com as ferramentas do Streamerz e mais nenhuma: sem terminal, sem arquivos, sem
internet, sem plugins ou hooks próprios.
