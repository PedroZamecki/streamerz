# Integrations / Spotify (gatilhos)

## Conectado

- Classe: gatilho
- Código: 99804
- Tipo: SpotifyConnected
- Categoria: Integrations/Spotify
- Requisitos: login no Spotify

Dispara depois que um login na API do Spotify dá certo.

### Quando

Dispara depois que um login na API do Spotify dá certo. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

Nenhum valor próprio do evento. Estes eventos falam da conexão da conta, não da reprodução.

## Desconectado

- Classe: gatilho
- Código: 99805
- Tipo: SpotifyDisconnected
- Categoria: Integrations/Spotify
- Requisitos: login no Spotify

Dispara quando a conta da API do Spotify é desconectada em Integrações.

### Quando

Dispara quando a conta da API do Spotify é desconectada em Integrações. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

Nenhum valor próprio do evento. Estes eventos falam da conexão da conta, não da reprodução.

## Erro

- Classe: gatilho
- Código: 99806
- Tipo: SpotifyError
- Categoria: Integrations/Spotify
- Requisitos: uma operação do Spotify

Dispara quando uma operação do Spotify ou o monitor local informa um erro.

### Quando

Dispara quando uma operação do Spotify ou o monitor local informa um erro. O argumento `spotifyError` o descreve.
Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyError`: o motivo da falha, legível.

Use `%spotifyError%` em um registro ou notificação. Reconecte em Integrações quando o login tiver expirado.

## Sessão local conectada

- Classe: gatilho
- Código: 99807
- Tipo: SpotifyLocalConnected
- Categoria: Integrations/Spotify
- Requisitos: monitoramento local do Spotify no Windows

Dispara quando a sessão de mídia local do Spotify aparece.

### Quando

Dispara quando a sessão de mídia local do Spotify aparece. Os argumentos `spotifyTitle`, `spotifyArtist` e `spotifyPlaying` descrevem a sessão. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyTitle`: o título da mídia local.
- `spotifyArtist`: o artista da mídia local.
- `spotifyPlaying`: se a sessão local está tocando, como booleano.

Esses valores existem quando uma faixa local é conhecida. O monitoramento local usa a sessão de mídia do Windows; não precisa de login na API. Por exemplo, use `%spotifyArtist% - %spotifyTitle%` em um overlay.

## Sessão local desconectada

- Classe: gatilho
- Código: 99808
- Tipo: SpotifyLocalDisconnected
- Categoria: Integrations/Spotify
- Requisitos: monitoramento local do Spotify no Windows

Dispara quando a sessão de mídia local do Spotify some.

### Quando

Dispara quando a sessão de mídia local do Spotify some. Os argumentos `spotifyTitle`, `spotifyArtist` e `spotifyPlaying` descrevem a sessão. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyTitle`: o título da mídia local.
- `spotifyArtist`: o artista da mídia local.
- `spotifyPlaying`: se a sessão local está tocando, como booleano.

Esses valores existem quando uma faixa local é conhecida. O monitoramento local usa a sessão de mídia do Windows; não precisa de login na API. Por exemplo, use `%spotifyArtist% - %spotifyTitle%` em um overlay.

## Música alterada

- Classe: gatilho
- Código: 99809
- Tipo: SpotifyTrackChanged
- Categoria: Integrations/Spotify
- Requisitos: monitoramento local do Spotify no Windows

Dispara quando o título ou o artista local muda.

### Quando

Dispara quando o título ou o artista local muda. Os argumentos `spotifyTitle`, `spotifyArtist` e `spotifyPlaying` descrevem a sessão. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyTitle`: o título da mídia local.
- `spotifyArtist`: o artista da mídia local.
- `spotifyPlaying`: se a sessão local está tocando, como booleano.

Esses valores existem quando uma faixa local é conhecida. O monitoramento local usa a sessão de mídia do Windows; não precisa de login na API. Por exemplo, use `%spotifyArtist% - %spotifyTitle%` em um overlay.

## Reprodução iniciada

- Classe: gatilho
- Código: 99825
- Tipo: SpotifyPlaybackStarted
- Categoria: Integrations/Spotify
- Requisitos: monitoramento local do Spotify no Windows

Dispara quando a sessão local começa a tocar.

### Quando

Dispara quando a sessão local começa a tocar. Os argumentos `spotifyTitle`, `spotifyArtist` e `spotifyPlaying` descrevem a sessão. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyTitle`: o título da mídia local.
- `spotifyArtist`: o artista da mídia local.
- `spotifyPlaying`: se a sessão local está tocando, como booleano.

Esses valores existem quando uma faixa local é conhecida. O monitoramento local usa a sessão de mídia do Windows; não precisa de login na API. Por exemplo, use `%spotifyArtist% - %spotifyTitle%` em um overlay.

## Reprodução pausada

- Classe: gatilho
- Código: 99826
- Tipo: SpotifyPlaybackPaused
- Categoria: Integrations/Spotify
- Requisitos: monitoramento local do Spotify no Windows

Dispara quando a sessão local para ou pausa.

### Quando

Dispara quando a sessão local para ou pausa. Os argumentos `spotifyTitle`, `spotifyArtist` e `spotifyPlaying` descrevem a sessão. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyTitle`: o título da mídia local.
- `spotifyArtist`: o artista da mídia local.
- `spotifyPlaying`: se a sessão local está tocando, como booleano.

Esses valores existem quando uma faixa local é conhecida. O monitoramento local usa a sessão de mídia do Windows; não precisa de login na API. Por exemplo, use `%spotifyArtist% - %spotifyTitle%` em um overlay.

## Song requested

- Classe: gatilho
- Código: 99830
- Tipo: SpotifySongRequested
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

O pedido de música de um espectador entrou na fila.

### Quando

O pedido de música de um espectador entrou na fila. Traz a música, quem pediu, a posição na fila e o tempo estimado até tocar. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyRequester`: o espectador que fez a operação.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyDurationMs`: a duração da música em milissegundos, quando conhecida.
- `spotifyPosition`: a posição do pedido, começando em um, quando conhecida.
- `spotifyTimeToPlay`: o tempo estimado até a música tocar, como `3m 30s`.
- `user`, `userName`, `userId`: quem pediu, como veio do chat, quando disponível.
- `spotifyRequestedBy`: o crédito de quem pediu, formatado.

Os valores da música podem faltar, por exemplo quando uma busca não acha nada. Os valores da ação de origem não são copiados automaticamente para este gatilho.

## Song request refused

- Classe: gatilho
- Código: 99831
- Tipo: SpotifySongRequestRefused
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

Um pedido de música foi recusado.

### Quando

Um pedido de música foi recusado. `spotifyReason` é notfound, blocked, explicit, unavailable, toolong, duplicate, limit, notallowed ou error. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyRequester`: o espectador que fez a operação.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyDurationMs`: a duração da música em milissegundos, quando conhecida.
- `spotifyReason`: o código da recusa listado acima.

Os valores da música podem faltar, por exemplo quando uma busca não acha nada. Os valores da ação de origem não são copiados automaticamente para este gatilho.

## Song request taken back

- Classe: gatilho
- Código: 99832
- Tipo: SpotifySongRequestTakenBack
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

Um pedido foi desfeito.

### Quando

Um pedido foi desfeito. Define `spotifyRequester` e a música. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyRequester`: o espectador que fez a operação.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyDurationMs`: a duração da música em milissegundos, quando conhecida.

Os valores da música podem faltar, por exemplo quando uma busca não acha nada. Os valores da ação de origem não são copiados automaticamente para este gatilho.

## Song skipped

- Classe: gatilho
- Código: 99833
- Tipo: SpotifySongSkipped
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

A música foi pulada por um comando ou votação (`spotifyReason` é command ou vote).

### Quando

A música foi pulada por um comando ou votação (`spotifyReason` é command ou vote). Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyRequester`: o espectador que fez a operação.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyDurationMs`: a duração da música em milissegundos, quando conhecida.
- `spotifyReason`: `command` ou `vote`.

Os valores da música podem faltar, por exemplo quando uma busca não acha nada. Os valores da ação de origem não são copiados automaticamente para este gatilho.

## Vote to skip

- Classe: gatilho
- Código: 99834
- Tipo: SpotifyVoteSkip
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

Um espectador votou para pular.

### Quando

Um espectador votou para pular. Define `spotifyRequester`. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyRequester`: o espectador que fez a operação.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyDurationMs`: a duração da música em milissegundos, quando conhecida.

Os valores da música podem faltar, por exemplo quando uma busca não acha nada. Os valores da ação de origem não são copiados automaticamente para este gatilho.

## Song blocked

- Classe: gatilho
- Código: 99835
- Tipo: SpotifySongBlocked
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

Uma música foi bloqueada com Block Song ou `!bansong`.

### Quando

Uma música foi bloqueada com Block Song ou `!bansong`. Define a música. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyRequester`: o espectador que fez a operação.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyDurationMs`: a duração da música em milissegundos, quando conhecida.

Os valores da música podem faltar, por exemplo quando uma busca não acha nada. Os valores da ação de origem não são copiados automaticamente para este gatilho.

## Volume alterado

- Classe: gatilho
- Código: 99836
- Tipo: SpotifyVolumeChanged
- Categoria: Integrations/Spotify/Playback
- Requisitos: Login na API do Spotify

O volume do player mudou.

### Quando

O volume do player mudou. `spotifyValue` é o volume novo e `spotifyPrevious` o antigo. Mudanças de volume, ordem aleatória, repetição e dispositivo são percebidas quando o Streamerz lê ou muda o player, não por consulta periódica. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyValue`: o novo volume de 0 a 100, como texto.
- `spotifyPrevious`: o valor visto antes, como texto.

O primeiro valor visto serve de referência e não dispara este evento. Uma leitura ou mudança posterior precisa ver um valor diferente; nenhuma consulta em segundo plano é acrescentada.

## Aleatório alterado

- Classe: gatilho
- Código: 99837
- Tipo: SpotifyShuffleChanged
- Categoria: Integrations/Spotify/Playback
- Requisitos: Login na API do Spotify

A ordem aleatória foi ligada ou desligada.

### Quando

A ordem aleatória foi ligada ou desligada. `spotifyValue` é true ou false. Mudanças de volume, ordem aleatória, repetição e dispositivo são percebidas quando o Streamerz lê ou muda o player, não por consulta periódica. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyValue`: o novo estado da ordem aleatória (`true` ou `false`), como texto.
- `spotifyPrevious`: o valor visto antes, como texto.

O primeiro valor visto serve de referência e não dispara este evento. Uma leitura ou mudança posterior precisa ver um valor diferente; nenhuma consulta em segundo plano é acrescentada.

## Repetição alterada

- Classe: gatilho
- Código: 99838
- Tipo: SpotifyRepeatChanged
- Categoria: Integrations/Spotify/Playback
- Requisitos: Login na API do Spotify

A repetição mudou para off, track ou context.

### Quando

A repetição mudou para off, track ou context. `spotifyValue` é o novo modo. Mudanças de volume, ordem aleatória, repetição e dispositivo são percebidas quando o Streamerz lê ou muda o player, não por consulta periódica. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyValue`: o novo modo de repetição (`off`, `track` ou `context`), como texto.
- `spotifyPrevious`: o valor visto antes, como texto.

O primeiro valor visto serve de referência e não dispara este evento. Uma leitura ou mudança posterior precisa ver um valor diferente; nenhuma consulta em segundo plano é acrescentada.

## Dispositivo alterado

- Classe: gatilho
- Código: 99839
- Tipo: SpotifyDeviceChanged
- Categoria: Integrations/Spotify/Playback
- Requisitos: Login na API do Spotify

O dispositivo que toca mudou.

### Quando

O dispositivo que toca mudou. `spotifyValue` é o nome dele. Mudanças de volume, ordem aleatória, repetição e dispositivo são percebidas quando o Streamerz lê ou muda o player, não por consulta periódica. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyValue`: o nome do novo dispositivo, como texto.
- `spotifyPrevious`: o valor visto antes, como texto.

O primeiro valor visto serve de referência e não dispara este evento. Uma leitura ou mudança posterior precisa ver um valor diferente; nenhuma consulta em segundo plano é acrescentada.

## Login expirado

- Classe: gatilho
- Código: 99840
- Tipo: SpotifyLoginExpired
- Categoria: Integrations/Spotify/Connection
- Requisitos: Login na API do Spotify

O Spotify se recusou a renovar o login (expirou ou foi revogado), então é preciso conectar de novo.

### Quando

O Spotify se recusou a renovar o login (expirou ou foi revogado), então é preciso conectar de novo. `spotifyError` traz o motivo. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyError`: o motivo da falha, legível.

Use `%spotifyError%` em um registro ou notificação. Reconecte em Integrações quando o login tiver expirado.

## Música curtida

- Classe: gatilho
- Código: 99841
- Tipo: SpotifySongLiked
- Categoria: Integrations/Spotify/Library
- Requisitos: Login na API do Spotify

Uma música foi salva nas curtidas pelo Streamerz.

### Quando

Uma música foi salva nas curtidas pelo Streamerz. `spotifyTitle`, `spotifyArtist` e `spotifyUri` a descrevem. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música salva pelo Streamerz, quando conhecida.

Curtir uma música em outro lugar não dispara este gatilho.

## Playlist alterada

- Classe: gatilho
- Código: 99842
- Tipo: SpotifyPlaylistChanged
- Categoria: Integrations/Spotify/Library
- Requisitos: Login na API do Spotify

Uma playlist foi criada, renomeada ou teve uma música adicionada ou removida por uma subação do Streamerz.

### Quando

Uma playlist foi criada, renomeada ou teve uma música adicionada ou removida por uma subação do Streamerz. `spotifyPlaylist` é o que foi informado. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Ative o gatilho na ação que deve rodar.

### Argumentos

- `spotifyPlaylist`: o link, URI, ID ou nome de criação da playlist informado à operação.

É o valor informado, nem sempre um ID de playlist. Edições feitas em outro lugar não disparam este gatilho.
