# YouTube / Memberships (gatilhos)

Membros do canal no YouTube: novos membros, marcos, presentes e chat só para membros.

## New Sponsor

- Classe: gatilho
- Código: 4008
- Tipo: YouTubeNewSponsor
- Categoria: YouTube/Memberships
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando um espectador vira membro do canal, ou sobe para um nível mais alto.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `levelName` | O nível de membro. |
| `isUpgrade` | Ligado quando o membro subiu de um nível mais baixo. |
| Os argumentos do autor | `user`, `userName`, `userId` e os outros que as mensagens do chat têm. |

### Quando

Quando o YouTube mostra uma mensagem de boas-vindas ou de mudança de nível no chat.

## Member Mile Stone

- Classe: gatilho
- Código: 4009
- Tipo: YouTubeMemberMileStone
- Categoria: YouTube/Memberships
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando a mensagem de marco de um membro é mostrada no chat, pelo número de meses como membro.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `months` | O número de meses. |
| `levelName` | O nível de membro. |
| `message` | O texto que o membro escreveu junto com o marco. |
| Os argumentos do autor | `user`, `userName`, `userId` e os outros que as mensagens do chat têm. |

### Quando

Quando o YouTube mostra uma mensagem de marco no chat.

## New Sponsor Only Started

- Classe: gatilho
- Código: 4010
- Tipo: YouTubeNewSponsorOnlyStarted
- Categoria: YouTube/Memberships
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando o chat passa a ser só para membros.

### Campos

Nenhum.

### Argumentos

Os argumentos do autor da mensagem que o YouTube mostra para a mudança, e os argumentos da transmissão.

### Quando

Quando a página do chat mostra que o chat só para membros foi ligado.

### Observações

- O Streamerz percebe a mudança pelo texto do aviso do chat, então um aviso com outra redação não é visto.

## New Sponsor Only Ended

- Classe: gatilho
- Código: 4011
- Tipo: YouTubeNewSponsorOnlyEnded
- Categoria: YouTube/Memberships
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando o chat só para membros é desligado.

### Campos

Nenhum.

### Argumentos

Os argumentos do autor da mensagem que o YouTube mostra para a mudança, e os argumentos da transmissão.

### Quando

Quando a página do chat mostra que o chat só para membros foi desligado.

### Observações

- O Streamerz percebe a mudança pelo texto do aviso do chat, então um aviso com outra redação não é visto.

## Membership Gift

- Classe: gatilho
- Código: 4014
- Tipo: YouTubeMembershipGift
- Categoria: YouTube/Memberships
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando um espectador presenteia outros com assinaturas de membro do canal.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `count` | O número de assinaturas, lido do aviso. |
| `tier` | O título do aviso, do YouTube. |
| Os argumentos do autor | `user`, `userName`, `userId` e os outros que as mensagens do chat têm. |

### Quando

Quando o YouTube mostra um aviso de compra de presentes no chat.

## Gift Membership Received

- Classe: gatilho
- Código: 4015
- Tipo: YouTubeGiftMembershipReceived
- Categoria: YouTube/Memberships
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando um espectador recebe uma assinatura de membro que alguém deu de presente.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `gifterUser` | O nome de quem presenteou, sem `@`. |
| `gifterUserName` | O nome de quem presenteou, como o YouTube mostra. |
| `gifterUserType` | Sempre `youtube`. |
| `message` | O texto do aviso. |
| Os argumentos do autor | `user`, `userName`, `userId` e os outros que as mensagens do chat têm. |

### Quando

Quando o YouTube mostra no chat que uma assinatura de membro foi recebida de presente.
