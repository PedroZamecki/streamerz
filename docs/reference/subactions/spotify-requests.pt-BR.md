# Integrations / Spotify / Song Requests (subações)

## Take back request

- Classe: subação
- Código: 99827
- Tipo: SpotifyTakeBackRequest
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

Desfaz o último pedido de música do espectador: ela é pulada quando tocar. Um moderador pode indicar `@user` ou um número na Consulta. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Pedido | `query` | Deixe em branco para o último pedido do espectador. Um moderador pode digitar `@name` ou o número de um pedido de Get song requests. As variáveis são expandidas. |

### Argumentos

- `spotifyQueued`: `true` como texto quando a operação dá certo, `false` quando é recusada ou falha.
- `spotifyError`: motivo da recusa ou falha; vazio em caso de sucesso.
- `spotifyReply`: a resposta configurada, ou o texto da falha. Acrescente Send Message to Live Chat para enviá-la.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyRequester`, `spotifyRequestedBy`: quem fez o pedido original, quando conhecido.

Estas etapas leem `user`, `userId` e os indicadores de cargo do espectador do gatilho. A etapa completa Spotify Song Request mostra em JSON as configurações avançadas de permissão e resposta.

### Exemplo

Deixe Pedido em branco em um comando de espectador para desfazer o último pedido dele.

## Skip song

- Classe: subação
- Código: 99828
- Tipo: SpotifySkipSong
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

Pula a música se o espectador pode (Quem, ou o próprio pedido) e a espera desde o último pulo acabou. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `who` | Cargo mínimo permitido: `everyone`, `subscribers`, `vips`, `moderators` ou `broadcaster`. Em branco, todos podem. |
| Pular própria música | `skipOwn` | `true` deixa o espectador pular a própria música pedida mesmo abaixo do cargo escolhido; `false` exige o cargo. Padrão: `true`. |
| Espera entre pulos | `skipCooldownMs` | Espera mínima depois de um pulo que deu certo, em milissegundos. `10000` são 10 segundos; zero é sem espera. As variáveis são expandidas. |

### Argumentos

- `spotifyQueued`: `true` como texto quando a operação dá certo, `false` quando é recusada ou falha.
- `spotifyError`: motivo da recusa ou falha; vazio em caso de sucesso.
- `spotifyReply`: a resposta configurada, ou o texto da falha. Acrescente Send Message to Live Chat para enviá-la.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyRequester`, `spotifyRequestedBy`: quem fez o pedido original, quando conhecido.

Estas etapas leem `user`, `userId` e os indicadores de cargo do espectador do gatilho. A etapa completa Spotify Song Request mostra em JSON as configurações avançadas de permissão e resposta.

### Exemplo

Defina Quem como `moderators`, Pular a própria música como `true` e Espera entre pulos como `10000`.

## Vote to skip

- Classe: subação
- Código: 99829
- Tipo: SpotifyVoteSkip
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

Conta um voto para pular; a música é pulada quando se chega a Votos necessários. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Votos necessários | `votesNeeded` | Quantos espectadores diferentes precisam votar. Em branco ou zero é um. Os votos zeram quando a música muda ou a votação a pula. |
| Espera entre pulos | `skipCooldownMs` | Espera mínima depois de um pulo que deu certo, em milissegundos. Zero é sem espera. As variáveis são expandidas. |

### Argumentos

- `spotifyQueued`: `true` como texto quando a operação dá certo, `false` quando é recusada ou falha.
- `spotifyError`: motivo da recusa ou falha; vazio em caso de sucesso.
- `spotifyReply`: a resposta configurada, ou o texto da falha. Acrescente Send Message to Live Chat para enviá-la.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyRequester`, `spotifyRequestedBy`: quem fez o pedido original, quando conhecido.
- `spotifyVotes`: votos atuais e necessários, como `2/3`. Votos repetidos do mesmo espectador são ignorados.

Estas etapas leem `user`, `userId` e os indicadores de cargo do espectador do gatilho. A etapa completa Spotify Song Request mostra em JSON as configurações avançadas de permissão e resposta.

### Exemplo

Defina Votos necessários como `3`; três espectadores diferentes precisam votar na mesma música.

## Block song

- Classe: subação
- Código: 99830
- Tipo: SpotifyBlockSong
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: Login na API do Spotify

Bloqueia a música que está tocando (ela é acrescentada à configuração `blockedSongs` do grupo) e a pula. A ação precisa pertencer a um grupo; senão, a operação falha. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a música atual na conta do Spotify.

### Argumentos

- `spotifyQueued`: `true` como texto quando a operação dá certo, `false` quando é recusada ou falha.
- `spotifyError`: motivo da recusa ou falha; vazio em caso de sucesso.
- `spotifyReply`: a resposta configurada, ou o texto da falha. Acrescente Send Message to Live Chat para enviá-la.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyRequester`, `spotifyRequestedBy`: quem fez o pedido original, quando conhecido.

Estas etapas leem `user`, `userId` e os indicadores de cargo do espectador do gatilho. A etapa completa Spotify Song Request mostra em JSON as configurações avançadas de permissão e resposta.

## Like song

- Classe: subação
- Código: 99831
- Tipo: SpotifyLikeSong
- Categoria: Integrations/Spotify/Library
- Requisitos: Login na API do Spotify

Salva a música que está tocando nas curtidas. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a música atual na conta do Spotify.

### Argumentos

- `spotifyQueued`: `true` como texto quando a operação dá certo, `false` quando é recusada ou falha.
- `spotifyError`: motivo da recusa ou falha; vazio em caso de sucesso.
- `spotifyReply`: a resposta configurada, ou o texto da falha. Acrescente Send Message to Live Chat para enviá-la.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`: a música afetada, quando conhecida.
- `spotifyRequester`, `spotifyRequestedBy`: quem fez o pedido original, quando conhecido.

Estas etapas leem `user`, `userId` e os indicadores de cargo do espectador do gatilho. A etapa completa Spotify Song Request mostra em JSON as configurações avançadas de permissão e resposta.

## Clear song requests

- Classe: subação
- Código: 99832
- Tipo: SpotifyClearRequests
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: nada

Esquece os pedidos de música que o Streamerz guarda. A fila do próprio Spotify não é tocada. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa os pedidos de música guardados pelo Streamerz.

### Argumentos

- `spotifyOk`: `true` como texto depois que a lista local de pedidos é limpa.

## Get song requests

- Classe: subação
- Código: 99833
- Tipo: SpotifyGetRequests
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: nada

Lista os pedidos de música pendentes que o Streamerz guarda, com quem pediu cada um. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa os pedidos de música guardados pelo Streamerz.

### Argumentos

- `spotifyRequestCount`: número de pedidos pendentes, como texto.
- `spotifyList`: lista legível, como `#1 Artist - Title (viewer) | #2 ...`.

## Open or close song requests

- Classe: subação
- Código: 99834
- Tipo: SpotifySetRequestsState
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: o modelo de pedidos de música (o grupo dele guarda as configurações)

Abre ou fecha os pedidos de música: enquanto fechados, o !sr responde que estão fechados. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Pedidos de música | `state` | Abrir, fechar ou o contrário do atual. |

### Argumentos

- `spotifyRequestsOpen`: `true` ou `false`, como texto.

### Observações

- Muda a configuração de pedidos abertos do grupo de pedidos de música: o grupo da própria ação quando é esse, senão o do modelo.

## Take back a viewer's requests

- Classe: subação
- Código: 99835
- Tipo: SpotifyTakeBackUserRequests
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: um login no Spotify

Desfaz todas as músicas que um espectador tem na espera: cada uma é pulada quando chegar a vez. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | O espectador, pelo nome. |

### Argumentos

- `spotifyTakenBack`: quantas foram desfeitas, como texto.

### Observações

- O Spotify não permite tirar uma música da fila dele, então o Streamerz pula cada uma quando começa, como faz o !remove.

## Block a viewer or artist

- Classe: subação
- Código: 99836
- Tipo: SpotifyBlockViewerOrArtist
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: o modelo de pedidos de música (o grupo dele guarda as configurações)

Adiciona um espectador aos bloqueados, ou um artista aos artistas bloqueados. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Bloquear | `what` | Um espectador ou um artista. |
| Nome (artista vazio: o que toca) | `value` | Quem bloquear. Para um artista, vazio é o artista da música que está tocando. |

### Argumentos

- `spotifyBlocked`: o nome que foi bloqueado.

## Change a song request rule

- Classe: subação
- Código: 99837
- Tipo: SpotifyChangeRequestRule
- Categoria: Integrations/Spotify/Song Requests
- Requisitos: o modelo de pedidos de música (o grupo dele guarda as configurações)

Muda uma das configurações dos pedidos de música, como músicas por espectador ou quem pode pedir. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Regra | `rule` | Qual configuração: quem pode pedir, músicas por espectador ou por inscrito, sem limite para, música mais longa, bloquear músicas explícitas, explícitas permitidas para, quem pode pular, o espectador pode pular a própria, votos para pular, espera entre pulos ou quem controla a reprodução. |
| Novo valor | `value` | O valor como você digitaria nas configurações do grupo: um número, `true` ou `false`, um tempo como `5:00` ou um cargo como `subscribers`. |

### Argumentos

- `spotifyRule`: o nome da configuração.
- `spotifyRuleValue`: o valor que ela tem agora.

### Observações

- Um valor que a configuração não aceita é recusado e registrado; a configuração fica como estava.

