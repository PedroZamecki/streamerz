# TikTok / Connection (gatilhos)

O Streamerz conectando e saindo de uma live do TikTok. Precisam de um canal do TikTok definido: o Streamerz conecta sozinho depois que ele é definido.

## Connected

- Classe: gatilho
- Código: 41008
- Tipo: TikTokConnected
- Categoria: TikTok/Connection
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando conectado à live do canal do TikTok.

### Campos

Nenhum.

### Argumentos

- `channel`: o canal como foi definido.
- `roomId`: o ID da sala da live.

### Quando

Dispara cada vez que o Streamerz conecta à sala da live, inclusive depois de uma queda e reconexão à mesma live. Quando a live é nova, Stream Online dispara primeiro.

### Observações

Nenhum.

## Disconnected

- Classe: gatilho
- Código: 41009
- Tipo: TikTokDisconnected
- Categoria: TikTok/Connection
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando a live do TikTok termina ou a conexão cai.

### Campos

Nenhum.

### Argumentos

- `channel`: o canal como foi definido.

### Quando

Dispara quando o Streamerz estava conectado e a conexão para. Isso acontece quando a live termina, a conexão falha, o canal não é encontrado ou a conexão é fechada à mão. Não dispara quando o Streamerz não estava conectado.

### Observações

- Quando a live termina, Stream Offline dispara primeiro, depois este.
