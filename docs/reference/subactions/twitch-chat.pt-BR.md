# Twitch / Chat (subações)

Subações que escrevem no chat de um canal da Twitch e as que limpam ou fixam mensagens.

## Send Message to Channel

- Classe: subação
- Código: 10
- Tipo: Message
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch: a conta do streamer e também a conta do bot quando Enviar pela conta do bot está ligado

Envia uma mensagem ao chat da Twitch, como o bot ou como o streamer. Variáveis como `%user%` são preenchidas primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Mensagem | `text` | O texto a enviar. Pode ter várias linhas. |
| Fixar mensagem | `pin` | Ligado ou desligado. É guardado, mas ainda não é usado. |
| Fixar até o fim da live | `pinToStreamEnd` | Ligado ou desligado. É guardado, mas ainda não é usado. |
| Enviar pela conta do bot | `useBot` | Ligado: a conta do bot envia. Desligado: a conta do streamer envia. |
| Usar o streamer se o bot não puder | `fallback` | Ligado: a conta do streamer envia quando a conta do bot não pode. |

### Argumentos

Nenhum valor definido.

### Observações

- Fixar mensagem e Fixar até o fim da live são guardados na ação, mas nada fixa a mensagem ainda.
- A conta substituta entra quando a conta do bot não está configurada ou o login dela expirou. Sem isso, a mensagem não é enviada e um erro é registrado.
- No modo de desenvolvimento, a mensagem é guardada para testes em vez de ser enviada.
- Esta subação envia o texto como está. A caixa de chat da página Chat também entende os comandos de
  chat da Twitch (`/commercial`, `/timeout`...), veja o guia de Chat.

## Send Announcement to Channel

- Classe: subação
- Código: 23
- Tipo: TwitchAnnounce
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch. Pela conta do streamer, ela precisa ser moderadora do canal (o dono conta).

Publica um anúncio no chat, mostrado em uma das cores de destaque da Twitch. As variáveis são preenchidas primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Anúncio | `text` | O anúncio. Pode ter várias linhas. |
| Cor (Primary/Blue/Green/Orange/Purple) | `color` | Texto: Primary, Blue, Green, Orange ou Purple. Qualquer outro valor, ou vazio, é Primary. |
| Enviar pela conta do bot | `useBot` | Ligado: a conta do bot envia. Desligado: a conta do streamer envia. |
| Usar o streamer se o bot não puder | `fallback` | Ligado: a conta do streamer envia quando a conta do bot não pode. |

### Argumentos

Nenhum valor definido.

### Observações

- Maiúsculas ou minúsculas no nome da cor não importam.
- A conta substituta funciona como em Send Message to Channel.

## Clear Chat Messages

- Classe: subação
- Código: 510
- Tipo: TwitchClearChatMessages
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch que modere o canal (o dono conta)

Limpa o chat do canal.

### Campos

Nenhum.

### Argumentos

- `clearSuccess`: verdadeiro quando o chat foi limpo, falso quando não foi.

### Observações

- Sempre roda como a conta do streamer. A conta do bot não é usada.
- O Streamerz tenta a chamada e registra o que a Twitch responde se ela recusar.

## Reply To Message

- Classe: subação
- Código: 560
- Tipo: ReplyToMessage
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch: a conta do streamer e também a conta do bot quando Enviar pela conta do bot está ligado

Envia uma mensagem como resposta a outra mensagem do chat. As variáveis são preenchidas primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Responder | `text` | O texto da resposta. Pode ter várias linhas. |
| ID da mensagem respondida | `replyId` | Texto: o ID da mensagem a responder. |
| Enviar pela conta do bot | `useBot` | Ligado: a conta do bot envia. Desligado: a conta do streamer envia. |
| Usar o streamer se o bot não puder | `fallback` | Ligado: a conta do streamer envia quando a conta do bot não pode. |

### Argumentos

Nenhum valor definido.

### Observações

- Quando `replyId` está vazio, o texto é enviado como uma mensagem normal.
- A conta substituta funciona como em Send Message to Channel.
- No modo de desenvolvimento, a resposta é guardada para testes em vez de ser enviada.

## Get Pinned Chat Message

- Classe: subação
- Código: 575
- Tipo: TwitchGetPinnedChatMessage
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch que modere o canal (o dono conta)

Lê a mensagem fixada no chat agora e coloca os dados dela nos argumentos.

### Campos

Nenhum.

### Argumentos

- `pinnedMessageId`: o ID da mensagem fixada.
- `pinnedMessage`: o texto da mensagem fixada.
- `pinnedUserId`: o ID de quem a escreveu.
- `pinnedUserName`: o nome de quem a escreveu.
- `pinnedByUserName`: o nome do moderador que a fixou.

Todos ficam vazios quando nada está fixado.

### Observações

- As subações de fixação (esta, Pin Chat Message, Updated Pinned Chat Message Duration e Unpin Chat Message) leem a mensagem fixada primeiro. As de atualizar e desafixar agem sobre a que está fixada naquele momento.

## Pin Chat Message

- Classe: subação
- Código: 576
- Tipo: TwitchPinChatMessage
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch que modere o canal (o dono conta)

Fixa uma mensagem do chat, pelo ID.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da mensagem | `messageId` | Texto: o ID da mensagem a fixar. As variáveis são preenchidas primeiro. |
| Duração (segundos) | `duration` | Um número inteiro: por quanto tempo a mensagem fica fixada. |

### Argumentos

Nenhum valor definido.

### Observações

- Uma duração 0 (ou nenhuma) deixa a mensagem fixada até a live terminar.
- A Twitch aceita durações de 30 segundos a 30 minutos.

## Updated Pinned Chat Message Duration

- Classe: subação
- Código: 577
- Tipo: TwitchUpdatePinnedChatMessageDuration
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch que modere o canal (o dono conta)

Muda por quanto tempo a mensagem fixada agora continua fixada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Duração (segundos) | `duration` | Um número inteiro: a nova duração. |

### Argumentos

Nenhum valor definido.

### Observações

- Se nada está fixado, nada muda e um erro é registrado.
- Uma duração 0 (ou nenhuma) não é enviada, então vale a mesma regra de Pin Chat Message.

## Unpin Chat Message

- Classe: subação
- Código: 578
- Tipo: TwitchUnpinChatMessage
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch que modere o canal (o dono conta)

Desafixa a mensagem fixada agora.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Se nada está fixado, um erro é registrado.

## Send and Pin Message

- Classe: subação
- Código: 99502
- Tipo: TwitchSendAndPinMessage
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Envia uma mensagem ao chat da Twitch e a fixa. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Mensagem | `text` | O texto a enviar. Variáveis como `%user%` são preenchidas primeiro. |
| Duração | `duration` | Por quanto tempo ela fica fixada (de 30 segundos a 30 minutos). 0: até a live terminar. |
| Enviar como o bot | `useBot` | Ligado: a conta do bot envia. Desligado: o streamer envia. |
| Usar o streamer se o bot não puder | `fallback` | Ligado: quando a conta escolhida não pode enviar, a outra envia. |

### Argumentos

- `messageId`: a mensagem enviada.
- `pinResult`: verdadeiro quando ela foi fixada.

## Send Whisper

- Classe: subação
- Código: 99503
- Tipo: TwitchSendWhisper
- Categoria: Twitch/Chat
- Requisitos: um login na Twitch

Envia um sussurro (mensagem privada) na Twitch. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |
| Mensagem | `text` | O texto a enviar. Variáveis como `%user%` são preenchidas primeiro. |
| Enviar como o bot | `useBot` | Ligado: a conta do bot envia. Desligado: o streamer envia. |

### Argumentos

- `whisperResult`: verdadeiro quando a Twitch aceitou.

### Observações

- A Twitch só deixa contas com telefone verificado sussurrarem e limita quantas pessoas novas elas podem sussurrar por dia.

## Set Bot Chat Colour

- Classe: subação
- Código: 99533
- Tipo: TwitchSetBotChatColor
- Categoria: Twitch/Chat
- Requisitos: o login do streamer na Twitch com mais permissões (Contas, Twitch, Permitir mais)

Define a cor de chat da conta do bot (senão a do streamer). Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| color | `color` | Um nome de cor como `blue_violet`, ou `#rrggbb` para contas com Turbo ou Prime. |

### Argumentos

Nenhum valor definido.
