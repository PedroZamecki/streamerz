# TikTok / Community (gatilhos)

Curtidas, seguidas, compartilhamentos, inscrições e entradas em uma live do TikTok. Precisam de um canal do TikTok definido: o Streamerz conecta à live dele sozinho.

## Like

- Classe: gatilho
- Código: 41003
- Tipo: TikTokLike
- Categoria: TikTok/Community
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando chegam curtidas ou toques na tela em uma live do TikTok.

### Campos

Nenhum.

### Argumentos

- `user`: o apelido do espectador, ou o ID único quando não há apelido.
- `channel`: o canal como foi definido.
- `likeCount`: as curtidas desta mensagem.
- `totalLikes`: o total de curtidas que o TikTok informa para a live.
- Os demais campos de usuário do evento, como `userId` e `uniqueId`.

### Quando

Dispara a cada mensagem de curtida que o TikTok envia. O TikTok agrupa curtidas, então uma mensagem pode valer várias (veja `likeCount`).

### Observações

Nenhum.

## Follow

- Classe: gatilho
- Código: 41004
- Tipo: TikTokFollow
- Categoria: TikTok/Community
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando um espectador segue o streamer no TikTok.

### Campos

Nenhum.

### Argumentos

- `user`: o apelido do espectador, ou o ID único quando não há apelido.
- `channel`: o canal como foi definido.
- Os demais campos de usuário do evento, como `userId` e `uniqueId`.

### Quando

Dispara quando o TikTok informa uma nova seguida durante a live.

### Observações

Nenhum.

## Share

- Classe: gatilho
- Código: 41005
- Tipo: TikTokShare
- Categoria: TikTok/Community
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando um espectador compartilha a live do TikTok.

### Campos

Nenhum.

### Argumentos

- `user`: o apelido do espectador, ou o ID único quando não há apelido.
- `channel`: o canal como foi definido.
- Os demais campos de usuário do evento, como `userId` e `uniqueId`.

### Quando

Dispara quando o TikTok informa um compartilhamento durante a live.

### Observações

Nenhum.

## Subscribe

- Classe: gatilho
- Código: 41006
- Tipo: TikTokSubscribe
- Categoria: TikTok/Community
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando um espectador se inscreve no canal do TikTok.

### Campos

Nenhum.

### Argumentos

- `user`: o apelido do espectador, ou o ID único quando não há apelido.
- `channel`: o canal como foi definido.
- `subMonth`: o mês da inscrição como o TikTok informa.
- Os demais campos de usuário do evento, como `userId` e `uniqueId`.

### Quando

Dispara quando o TikTok informa uma inscrição durante a live.

### Observações

Nenhum.

## Join

- Classe: gatilho
- Código: 41007
- Tipo: TikTokJoin
- Categoria: TikTok/Community
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando um espectador entra na live do TikTok.

### Campos

Nenhum.

### Argumentos

- `user`: o apelido do espectador, ou o ID único quando não há apelido.
- `channel`: o canal como foi definido.
- Os demais campos de usuário do evento, como `userId` e `uniqueId`.

### Quando

Dispara quando o TikTok informa que um espectador entrou na live.

### Observações

Nenhum.
