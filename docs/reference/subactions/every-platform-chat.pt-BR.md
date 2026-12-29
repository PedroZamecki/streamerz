# Every Platform / Chat (subações)

Subações de chat que agem em cada plataforma escolhida, ou na de onde veio o gatilho.

## Send Message

- Classe: subação
- Código: 99720
- Tipo: AllSendMessage
- Categoria: Every Platform/Chat
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Envia uma mensagem ao chat de cada plataforma escolhida, ou da de onde veio o gatilho. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Plataformas | `platforms` | As plataformas em que agir, marcadas. Nenhuma marcada: a plataforma de onde veio o gatilho. |
| Mensagem | `text` | O texto a enviar. Variáveis como `%user%` são preenchidas primeiro. |
| Enviar como o bot | `useBot` | Ligado: a conta do bot envia. Desligado: o streamer envia. |
| Usar o streamer se o bot não puder | `fallback` | Ligado: quando a conta escolhida não pode enviar, a outra envia. |

### Argumentos

Nenhum valor definido.

### Observações

- YouTube e TikTok enviam com a conta que têm; Enviar pela conta do bot vale para Twitch e Kick.

## Reply to Message

- Classe: subação
- Código: 99721
- Tipo: AllReplyToMessage
- Categoria: Every Platform/Chat
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Responde à mensagem que iniciou a ação, na plataforma dela. Twitch e Kick respondem a ela; YouTube e TikTok colocam o nome na frente. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Mensagem | `messageId` | Qual mensagem: a que iniciou a ação (`%msgId%`, o padrão) ou o ID de uma mensagem. |
| Mensagem | `text` | O texto a enviar. Variáveis como `%user%` são preenchidas primeiro. |
| Enviar como o bot | `useBot` | Ligado: a conta do bot envia. Desligado: o streamer envia. |
| Usar o streamer se o bot não puder | `fallback` | Ligado: quando a conta escolhida não pode enviar, a outra envia. |

### Argumentos

Nenhum valor definido.

## Pin Message

- Classe: subação
- Código: 99723
- Tipo: AllPinMessage
- Categoria: Every Platform/Chat
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Fixa a mensagem que iniciou a ação, na plataforma dela (Twitch, TikTok). Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Mensagem | `messageId` | Qual mensagem: a que iniciou a ação (`%msgId%`, o padrão) ou o ID de uma mensagem. |
| Duração | `duration` | Por quanto tempo ela fica fixada na Twitch (de 30 segundos a 30 minutos). 0: até a live terminar. |

### Argumentos

Nenhum valor definido.

## Unpin Message

- Classe: subação
- Código: 99724
- Tipo: AllUnpinMessage
- Categoria: Every Platform/Chat
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Desafixa a mensagem fixada, na plataforma de onde veio o gatilho (Twitch, TikTok). Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

## Shoutout

- Classe: subação
- Código: 99732
- Tipo: AllShoutout
- Categoria: Every Platform/Chat
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Dá um shoutout a alguém: o shoutout da própria Twitch e uma mensagem nas outras plataformas escolhidas. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Plataformas | `platforms` | As plataformas em que agir, marcadas. Nenhuma marcada: a plataforma de onde veio o gatilho. |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |
| Mensagem | `text` | A mensagem para as plataformas sem shoutout, como `Go follow @%targetUser%!`. Vazio: só a Twitch. |

### Argumentos

Nenhum valor definido.
