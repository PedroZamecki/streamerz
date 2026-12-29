# Core / AI (gatilhos)

O que inicia uma ação que tem uma IA dentro. Só no Streamerz: o Streamer.bot não tem este gatilho e o pula em uma exportação. [Ask AI](../../ASK-AI.pt-BR.md#uma-ia-que-responde-o-chat) tem um modelo que o usa.

## Chat Gathered

- Classe: gatilho
- Código: 99343
- Tipo: ChatGathered
- Categoria: Core/AI
- Requisitos: um chat para ler

Dispara com as mensagens que merecem resposta, algumas por vez, para uma IA ser perguntada uma vez e não a cada mensagem.

### Quando

A primeira mensagem que serve começa a espera. Quando ela acaba, a ação roda com todas as mensagens que serviram nesse tempo. Sem palavras e com as duas chaves desligadas, toda mensagem serve. Enquanto ninguém diz nada que sirva, nada roda.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Palavras que contam | `words` | Uma por linha, um comando, um nome ou algumas palavras. Palavras inteiras, com maiúsculas ou não. |
| Perguntas contam | `questions` | Ligado: qualquer mensagem com interrogação. |
| O que dizem a mim ou ao bot conta | `mentions` | Ligado: mensagens com o seu nome ou o do bot, e respostas a um dos dois. |
| Espera depois da primeira mensagem | `wait` | Em segundos. Vazio: 0. |
| Rodar na hora com esta quantidade de mensagens | `most` | Elas não esperam o tempo acabar. Vazio: 20. É também o máximo de uma vez: enquanto descansa, ficam as mais novas. |
| Tempo mínimo entre duas vezes | `pause` | Em segundos. O que chega nesse meio tempo espera. Vazio: 0. |
| Deixar cada espectador de fora por quanto tempo depois | `viewerPause` | Em segundos, depois de uma vez com algo dele. Vazio: 0. |
| Plataformas | `platforms` | As plataformas a ler, marcadas. Nenhuma marcada: todas elas. |
| Pular comandos | `skipCommands` | Ligado (o padrão): mensagens que começam com `!` ficam de fora, menos as que têm as suas palavras. |
| Incluir o que eu escrevo | `streamer` | Ligado: suas próprias mensagens também contam. O que o Streamerz enviou como você, nunca. |
| Deixar de fora | `skipUsers` | Um por linha: bots. A conta do bot do Streamerz sempre fica de fora. |

Qualquer um deles aceita uma variável do grupo da ação, como `%group.words%`.

### Argumentos

- `chatText`, `chatLog`, `chatCount`, `chatViewerCount` e `chatViewers`: as mensagens, como em [Get Recent Chat](../subactions/core-ai.pt-BR.md). No For Each cada espectador traz `msgId`, a mensagem mais nova dele, para responder a ela.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Observações

- Sussurros nunca são lidos, e uma mensagem apagada por um moderador enquanto esperava fica de fora.
- O que espera fica só na memória: quando o Streamerz fecha, essas mensagens não são respondidas depois.
