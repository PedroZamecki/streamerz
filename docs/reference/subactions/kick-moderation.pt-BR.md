# Kick / Moderation (subações)

Bane, desbane, dá e tira castigo de usuários da Kick.

## Ban User

- Classe: subação
- Código: 35040
- Tipo: KickBanUser
- Categoria: Kick/Moderation
- Requisitos: um login de streamer na Kick

Bane um usuário do canal da Kick. As variáveis são preenchidas primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |
| Motivo | `reason` | O motivo enviado à Kick com o banimento. |

### Argumentos

- `banResult`: verdadeiro quando a Kick aceitou o banimento.
- `bannedUser` e `bannedUserName`: o login como foi digitado.
- `bannedUserType`: `kick`.

### Observações

- O banimento é feito com a conta do streamer. A conta do bot nunca é usada aqui.
- O motivo é cortado em 100 caracteres.
- O Streamerz não verifica aqui o papel da conta. A Kick decide o que a conta do streamer pode fazer.

## Unban User

- Classe: subação
- Código: 35041
- Tipo: KickUnbanUser
- Categoria: Kick/Moderation
- Requisitos: um login de streamer na Kick

Remove o banimento de um usuário no canal da Kick.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

- `unbanResult`: verdadeiro quando a Kick aceitou o desbanimento.
- `unbannedUser` e `unbannedUserName`: o login como foi digitado.
- `unbannedUserType`: `kick`.

### Observações

- A Kick usa a mesma chamada para remover um banimento e um castigo, então isto também encerra um castigo.
- A mudança é feita com a conta do streamer. A conta do bot nunca é usada aqui.

## Timeout User

- Classe: subação
- Código: 35042
- Tipo: KickTimeoutUser
- Categoria: Kick/Moderation
- Requisitos: um login de streamer na Kick

Dá castigo (timeout) a um usuário do canal da Kick por um número de segundos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |
| Duração (segundos) | `duration` | Quanto tempo o castigo dura, em segundos. |
| Motivo | `reason` | O motivo enviado à Kick com o castigo. |

### Argumentos

- `timeoutResult`: verdadeiro quando a Kick aceitou o castigo.
- `timedOutUser` e `timedOutUserName`: o login como foi digitado.
- `timedOutUserType`: `kick`.

### Observações

- A Kick conta em minutos inteiros. Os segundos são arredondados para cima, e o tempo fica entre 1 minuto e 7 dias.
- O motivo é cortado em 100 caracteres.
- A mudança é feita com a conta do streamer. A conta do bot nunca é usada aqui.

## UnTimeout User

- Classe: subação
- Código: 35043
- Tipo: KickUnTimeoutUser
- Categoria: Kick/Moderation
- Requisitos: um login de streamer na Kick

Encerra o castigo de um usuário no canal da Kick.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

- `unTimedOutResult`: verdadeiro quando a Kick aceitou a mudança.
- `unTimedOutUser` e `unTimedOutUserName`: o login como foi digitado.
- `unTimedOutUserType`: `kick`.

### Observações

- A Kick não tem uma chamada separada para isso, então é usada a de desbanimento.
- A mudança é feita com a conta do streamer. A conta do bot nunca é usada aqui.

## Delete Message

- Classe: subação
- Código: 35044
- Tipo: KickDeleteMessage
- Categoria: Kick/Moderation
- Requisitos: um login de streamer na Kick

Apaga uma mensagem no chat da Kick pelo ID.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da mensagem | `messageId` | O ID da mensagem do chat da Kick a apagar. |

### Argumentos

- `deleteMessageResult`: verdadeiro quando a Kick aceitou a exclusão.
