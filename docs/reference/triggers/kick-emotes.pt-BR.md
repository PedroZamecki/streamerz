# Kick / Emotes (gatilhos)

Gatilhos para emotes do 7TV adicionados ou removidos do conjunto de emotes do canal na Kick.

## Seven TVEmote Added

- Classe: gatilho
- Código: 35021
- Tipo: KickSevenTVEmoteAdded
- Categoria: Kick/Emotes
- Requisitos: um login na Kick (a conta do streamer) e a Kick conectada

Dispara quando um emote do 7TV é adicionado ao conjunto de emotes do canal.

### Campos

Nenhum.

### Argumentos

- `emote`: o nome do emote.
- `imageUrl`: o endereço da imagem do emote na CDN do 7TV.

### Quando

Quando o 7TV informa um emote adicionado ao conjunto do canal. O Streamerz só observa o conjunto enquanto a Kick está conectada e uma ação usa um dos gatilhos de emote do 7TV.

### Observações

- A observação usa o ID de usuário da Kick da conta do streamer, então precisa de um login na Kick.

## Seven TVEmote Removed

- Classe: gatilho
- Código: 35022
- Tipo: KickSevenTVEmoteRemoved
- Categoria: Kick/Emotes
- Requisitos: um login na Kick (a conta do streamer) e a Kick conectada

Dispara quando um emote do 7TV é removido do conjunto de emotes do canal.

### Campos

Nenhum.

### Argumentos

- `emote`: o nome do emote.
- `imageUrl`: o endereço da imagem do emote na CDN do 7TV.

### Quando

Quando o 7TV informa um emote removido do conjunto do canal. A mesma observação de Seven TVEmote Added atende os dois.

### Observações

- A observação usa o ID de usuário da Kick da conta do streamer, então precisa de um login na Kick.
