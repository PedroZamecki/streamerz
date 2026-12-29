# TikTok / Stream (gatilhos)

O estado de uma live do TikTok: os espectadores, e quando começa e termina. Precisam de um canal do TikTok definido: o Streamerz conecta à live dele sozinho.

## Viewer Count Update

- Classe: gatilho
- Código: 41010
- Tipo: TikTokViewerCountUpdate
- Categoria: TikTok/Stream
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando a contagem de espectadores da live do TikTok muda, com os maiores espectadores em moedas.

### Campos

Nenhum.

### Argumentos

- `viewerCount`: o número de espectadores agora.
- `topViewers`: uma lista dos espectadores que mais enviaram moedas, cada um com `coinCount` e os campos de usuário.
- `channel`: o canal como foi definido.

### Quando

Dispara quando a contagem de espectadores do TikTok difere da última vista nesta live. Uma contagem igual não dispara.

### Observações

Nenhum.

## Stream Online

- Classe: gatilho
- Código: 41011
- Tipo: TikTokStreamOnline
- Categoria: TikTok/Stream
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando uma nova live do TikTok é encontrada.

### Campos

Nenhum.

### Argumentos

- `channel`: o canal como foi definido.
- `roomId`: o ID da nova sala da live.

### Quando

Dispara quando o Streamerz conecta a uma sala de live que ainda não tinha visto. Os totais da live (curtidas, moedas e maiores presenteadores) recomeçam nesse momento.

### Observações

- Voltar à mesma live depois de uma queda não dispara de novo.

## Stream Offline

- Classe: gatilho
- Código: 41012
- Tipo: TikTokStreamOffline
- Categoria: TikTok/Stream
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando a live do TikTok termina, com os espectadores, curtidas e moedas dela.

### Campos

Nenhum.

### Argumentos

- `isLive`: false.
- `roomId`: o ID da sala da live.
- `viewerCount`: os espectadores quando a live terminou.
- `totalLikes`: o total de curtidas da live.
- `totalCoins`: o total de moedas enviadas na live.
- `channel`: o canal como foi definido.

### Quando

Dispara quando o TikTok envia a mensagem de que a live terminou, enquanto o Streamerz está conectado a ela.

### Observações

- Disconnected dispara logo depois deste. O Streamerz então espera a próxima live.
