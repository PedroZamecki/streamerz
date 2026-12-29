# Twitch / Guest Star (subações)

O Guest Star da Twitch: sessões de convidados, convites e as vagas onde os convidados ficam. O Streamerz ainda não executa essas subações.

## Get Channel Guest Star Settings

- Classe: subação
- Código: 520
- Tipo: TwitchGetChannelGuestStarSettings
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Leria as configurações de Guest Star do canal.

### Campos

Nenhum.

### Argumentos

- `moderatorSendLiveEnabled`, `slotCount`, `browserSourceAudioEnabled`, `groupLayout`, `browserSourceToken`: as configurações do canal.

### Observações

- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Update Channel Guest Star Settings

- Classe: subação
- Código: 521
- Tipo: TwitchUpdateChannelGuestStarSettings
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Mudaria as configurações de Guest Star do canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Moderador envia ao vivo | `moderatorSendLiveEnabled` | Verdadeiro ou falso. |
| Número de vagas | `slotCount` | Um número inteiro. |
| Áudio ligado | `browserSourceAudioEnabled` | Verdadeiro ou falso. |
| Layout do grupo | `groupLayout` | Texto. |
| Recriar as fontes | `regenerateBrowserSources` | Verdadeiro ou falso. |

### Argumentos

Nenhum valor definido.

### Observações

- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Get Guest Star Session

- Classe: subação
- Código: 522
- Tipo: TwitchGetGuestStarSession
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Leria a sessão atual de Guest Star do canal.

### Campos

Nenhum.

### Argumentos

- `guestStarSessionId`: a sessão.
- `guestCount`: quantos convidados.
- `guest0UserId`, `guest0User`, `guest0UserName`, `guest0Slot`, `guest0IsLive`, `guest0Volume` e assim por diante para cada um.

### Observações

- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Create Guest Star Session

- Classe: subação
- Código: 523
- Tipo: TwitchCreateGuestStarSession
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Iniciaria uma sessão de Guest Star.

### Campos

Nenhum.

### Argumentos

- `guestStarSessionId`: a nova sessão.
- `guestCount`, `guest0UserId`... como Get Guest Star Session.

### Observações

- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## End Guest Star Session

- Classe: subação
- Código: 524
- Tipo: TwitchEndGuestStarSession
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Encerraria a sessão de Guest Star atual.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Age na sessão que está rodando agora; sem uma, falha com uma linha no registro.
- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Get Guest Star Invites

- Classe: subação
- Código: 525
- Tipo: TwitchGetGuestStarInvites
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Leria os convites de Guest Star pendentes.

### Campos

Nenhum.

### Argumentos

- `inviteCount`: quantos convites.
- `invite0UserId`, `invite0Status`, `invite0InvitedAt` e assim por diante para cada um.

### Observações

- Age na sessão que está rodando agora; sem uma, falha com uma linha no registro.
- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Send Guest Star Invite

- Classe: subação
- Código: 526
- Tipo: TwitchSendGuestStarInvite
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Convidaria um usuário para a sessão de Guest Star.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login de um usuário. |

### Argumentos

Nenhum valor definido.

### Observações

- Age na sessão que está rodando agora; sem uma, falha com uma linha no registro.
- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Delete Guest Star Invite

- Classe: subação
- Código: 527
- Tipo: TwitchDeleteGuestStarInvite
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Removeria o convite de Guest Star de um usuário.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login de um usuário. |

### Argumentos

Nenhum valor definido.

### Observações

- Age na sessão que está rodando agora; sem uma, falha com uma linha no registro.
- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Assign Guest Star Slot

- Classe: subação
- Código: 528
- Tipo: TwitchAssignGuestStarSlot
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Colocaria um usuário em uma vaga de Guest Star.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login de um usuário. |
| Vaga | `slot` | Um número inteiro. |

### Argumentos

Nenhum valor definido.

### Observações

- Age na sessão que está rodando agora; sem uma, falha com uma linha no registro.
- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Update Guest Star Slot

- Classe: subação
- Código: 529
- Tipo: TwitchUpdateGuestStarSlot
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Moveria um convidado de uma vaga para outra.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Vaga de origem | `sourceSlot` | Um número inteiro. |
| Vaga de destino | `destinationSlot` | Um número inteiro. |

### Argumentos

Nenhum valor definido.

### Observações

- Age na sessão que está rodando agora; sem uma, falha com uma linha no registro.
- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Delete Guest Star Slot

- Classe: subação
- Código: 530
- Tipo: TwitchDeleteGuestStarSlot
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Removeria um usuário de uma vaga de Guest Star.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login de um usuário. |
| Vaga | `slot` | Um número inteiro. |

### Argumentos

Nenhum valor definido.

### Observações

- Age na sessão que está rodando agora; sem uma, falha com uma linha no registro.
- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.

## Update Guest Star Slot Settings

- Classe: subação
- Código: 531
- Tipo: TwitchUpdateGuestStarSlotSettings
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como moderador do canal (algumas configurações: o streamer)

Mudaria áudio, vídeo, estado ao vivo e volume de uma vaga.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Vaga | `slot` | Um número inteiro. |
| Áudio ligado | `audioEnabled` | Verdadeiro ou falso. |
| Vídeo ligado | `videoEnabled` | Verdadeiro ou falso. |
| Ao vivo | `live` | Verdadeiro ou falso. |
| Volume | `volume` | Um número. |

### Argumentos

Nenhum valor definido.

### Observações

- Age na sessão que está rodando agora; sem uma, falha com uma linha no registro.
- A Twitch ainda chama a API do Guest Star de beta, e ela ainda não foi testada em um canal ao vivo com o Streamerz.
