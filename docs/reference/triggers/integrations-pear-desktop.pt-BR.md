# Integrations / Pear Desktop (gatilhos)

## Conectado

- Classe: gatilho
- Código: 99940
- Tipo: PearConnected
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando o Streamerz conecta ao API Server do Pear Desktop.

### Quando

Dispara quando o Streamerz conecta ao API Server do Pear Desktop. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

Nenhum valor próprio do evento.

## Desconectado

- Classe: gatilho
- Código: 99941
- Tipo: PearDisconnected
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando a conexão com o Pear Desktop termina: ele fechou, a aprovação foi retirada ou foi desligada.

### Quando

Dispara quando a conexão com o Pear Desktop termina: ele fechou, a aprovação foi retirada ou foi desligada. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

Nenhum valor próprio do evento.

## Erro

- Classe: gatilho
- Código: 99942
- Tipo: PearError
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando uma etapa do Pear Desktop ou a conexão falha.

### Quando

Dispara quando uma etapa do Pear Desktop ou a conexão falha. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearError`: o que deu errado.

## Faixa alterada

- Classe: gatilho
- Código: 99943
- Tipo: PearTrackChanged
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando outra música começa no Pear Desktop.

### Quando

Dispara quando outra música começa no Pear Desktop. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: a música.
- `pearPlaying`: se está tocando.

## Reprodução iniciada

- Classe: gatilho
- Código: 99944
- Tipo: PearPlaybackStarted
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando o Pear Desktop começa ou volta a tocar.

### Quando

Dispara quando o Pear Desktop começa ou volta a tocar. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: a música.
- `pearPlaying`: `true`.

## Reprodução pausada

- Classe: gatilho
- Código: 99945
- Tipo: PearPlaybackPaused
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando o Pear Desktop pausa.

### Quando

Dispara quando o Pear Desktop pausa. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: a música.
- `pearPlaying`: `false`.

## Música pedida

- Classe: gatilho
- Código: 99946
- Tipo: PearSongRequested
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando o pedido de música de um espectador é adicionado.

### Quando

Dispara quando o pedido de música de um espectador é adicionado. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearRequester`: quem pediu. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: a música, quando conhecida.
- `user`, `userName`, `userId`: o espectador.
- `pearPosition`, `pearTimeToPlay`, `pearRequestedBy`: onde está e quando toca.

## Pedido recusado

- Classe: gatilho
- Código: 99947
- Tipo: PearSongRequestRefused
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando um pedido de música é recusado.

### Quando

Dispara quando um pedido de música é recusado. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearRequester`: quem pediu. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: a música, quando conhecida.
- `pearReason`: `notallowed`, `notfound`, `blocked`, `explicit`, `unavailable`, `toolong`, `duplicate`, `limit` ou `error`.

## Pedido retirado

- Classe: gatilho
- Código: 99948
- Tipo: PearSongRequestTakenBack
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando um pedido de música é desfeito.

### Quando

Dispara quando um pedido de música é desfeito. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearRequester`: quem pediu. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: a música, quando conhecida.

## Música pulada

- Classe: gatilho
- Código: 99949
- Tipo: PearSongSkipped
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando uma música é pulada por um comando ou por votação.

### Quando

Dispara quando uma música é pulada por um comando ou por votação. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearRequester`: quem pediu. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: a música, quando conhecida.
- `pearReason`: `command` ou `vote`.

## Voto para pular

- Classe: gatilho
- Código: 99950
- Tipo: PearVoteSkip
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando um espectador vota para pular a música.

### Quando

Dispara quando um espectador vota para pular a música. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearRequester`: quem pediu. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: a música, quando conhecida.

## Música bloqueada

- Classe: gatilho
- Código: 99951
- Tipo: PearSongBlocked
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando um moderador bloqueia a música que está tocando: ela é pulada e nunca mais é aceita.

### Quando

Dispara quando um moderador bloqueia a música que está tocando: ela é pulada e nunca mais é aceita. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearRequester`: quem pediu. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: a música, quando conhecida.

## Música curtida

- Classe: gatilho
- Código: 99952
- Tipo: PearSongLiked
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando a música que está tocando é curtida pelo chat.

### Quando

Dispara quando a música que está tocando é curtida pelo chat. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: a música.

## Volume alterado

- Classe: gatilho
- Código: 99953
- Tipo: PearVolumeChanged
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando o volume do Pear Desktop muda.

### Quando

Dispara quando o volume do Pear Desktop muda. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearValue`: o volume agora.
- `pearPrevious`: o volume de antes.

## Repetição alterada

- Classe: gatilho
- Código: 99954
- Tipo: PearRepeatChanged
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando a repetição do Pear Desktop muda.

### Quando

Dispara quando a repetição do Pear Desktop muda. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearValue`: `NONE`, `ALL` ou `ONE`.
- `pearPrevious`: o que era antes.

## Ordem aleatória alterada

- Classe: gatilho
- Código: 99955
- Tipo: PearShuffleChanged
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Dispara quando a ordem aleatória é ligada ou desligada.

### Quando

Dispara quando a ordem aleatória é ligada ou desligada. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `pearValue`: `true` ou `false`.
- `pearPrevious`: o que era antes.
