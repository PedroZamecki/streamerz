# Twitch / Guest Star (gatilhos)

O Guest Star da Twitch: as sessões em que convidados entram na live, os convidados e as posições deles, e as configurações de uma sessão.

## Guest Star Session Begin

- Classe: gatilho
- Código: 165
- Tipo: TwitchGuestStarSessionBegin
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como streamer

Inicia as ações dele quando uma sessão do Guest Star começa neste canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `broadcastIsAffiliate`, `broadcastIsPartner`: sempre false.
- `sessionId`: o ID da sessão.

### Quando

Quando a Twitch envia o evento de início de sessão (`channel.guest_star_session.begin`).

### Observações

- Só o login do próprio streamer recebe eventos do Guest Star. O login de um moderador não recebe.

## Guest Star Session End

- Classe: gatilho
- Código: 166
- Tipo: TwitchGuestStarSessionEnd
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como streamer

Inicia as ações dele quando uma sessão do Guest Star termina neste canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `broadcastIsAffiliate`, `broadcastIsPartner`: sempre false.
- `sessionId`: o ID da sessão.

### Quando

Quando a Twitch envia o evento de fim de sessão (`channel.guest_star_session.end`).

### Observações

- Só o login do próprio streamer recebe eventos do Guest Star. O login de um moderador não recebe.

## Guest Star Guest Update

- Classe: gatilho
- Código: 167
- Tipo: TwitchGuestStarGuestUpdate
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como streamer

Inicia as ações dele quando um convidado de uma sessão do Guest Star muda, com o convidado, a posição e o áudio e vídeo do anfitrião.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `broadcastIsAffiliate`, `broadcastIsPartner`: sempre false.
- `sessionId`: o ID da sessão.
- `moderatorUserName`, `moderatorUserLogin`, `moderatorUserId`: o moderador que cuidou do convidado.
- `guestUserName`, `guestUserLogin`, `guestUserId`: o convidado.
- `slotId`: a posição em que o convidado está.
- `state`: o estado do convidado, como a Twitch envia.
- `hostVideoEnabled`, `hostAudioEnabled`, `hostVolume`: o vídeo, o áudio e o volume do anfitrião para o convidado.

### Quando

Quando a Twitch envia o evento de atualização de convidado (`channel.guest_star_guest.update`).

### Observações

- Só o login do próprio streamer recebe eventos do Guest Star. O login de um moderador não recebe.

## Guest Star Slot Update

- Classe: gatilho
- Código: 168
- Tipo: TwitchGuestStarSlotUpdate
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como streamer

Pensado para iniciar as ações dele quando uma posição de uma sessão do Guest Star muda.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Ainda não dispara (veja Observações).

### Observações

- O Streamerz ainda não dispara isto.

## Guest Star Settings Update

- Classe: gatilho
- Código: 169
- Tipo: TwitchGuestStarSettingsUpdate
- Categoria: Twitch/Guest Star
- Requisitos: um login na Twitch como streamer

Inicia as ações dele quando as configurações do Guest Star deste canal mudam.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `broadcastIsAffiliate`, `broadcastIsPartner`: sempre false.
- `isModeratorSendLiveEnabled`: se os moderadores podem colocar convidados ao vivo.
- `slotCount`: quantas posições de convidado a sessão tem.
- `isBrowserSourceAudioEnabled`: se a fonte de navegador dos convidados envia áudio.
- `groupLayout`: a disposição dos convidados no grupo.

### Quando

Quando a Twitch envia o evento de atualização de configurações (`channel.guest_star_settings.update`).

### Observações

- Só o login do próprio streamer recebe eventos do Guest Star. O login de um moderador não recebe.
